# Product Positioning — Issue Tracker

## One-line positioning

Issue Tracker is a local-first, issue-based control plane for coding agents.

## Founder-style thesis

The first wave of agent tooling treated task state as either SaaS project-management data, a markdown checklist, or opaque agent memory. None of those is the right primitive for autonomous local agents that need to coordinate work, mutate state safely, and leave an audit trail.

Issue Tracker should be the boring, inspectable substrate that sits next to the codebase: one binary, one SQLite file, one server, explicit actor identities, scoped tokens, append-only events, and a review record that answers: agent가 어떤 일을 맡았고, 어떤 권한으로 바꿨고, 사람이 무엇을 승인해야 하는가?

## First user

The first user is not a generic project manager.

The first user is a technical founder, agent-framework builder, or automation-heavy engineer running multiple agents against one or more local repos. They need agents to create, claim, update, comment on, and link work items without handing them broad SaaS credentials or accepting an unstructured memory blob as the source of truth.

Secondary users come later:

1. Small engineering teams that want service actors without SaaS dependency.
2. AI coding harness users who need an MCP-native backlog for agent tasks.
3. Platform teams standardizing local dev-agent workflows.

Do not dilute the wedge for general PM workflows before the first user can succeed in minutes.

## Sharp wedge

AI agents need a task substrate that is:

- local and fast to bootstrap,
- scriptable from CLI and HTTP,
- callable through MCP without custom integration glue,
- safe for autonomous actors through explicit identities, tokens, and scopes,
- auditable through append-only events,
- portable across machines, repos, and agent harnesses.

Traditional trackers optimize for human planning, notifications, dashboards, and cross-org reporting. Issue Tracker should optimize for **agent-native coordination and auditability**.

## Killer workflow: Agent Alignment Review

A developer starts from zero and, in under five minutes:

1. Downloads or builds one binary.
2. Runs `issue-tracker init --name my-workspace --project CORE`.
3. Creates scoped actor tokens for an agent and an independent reviewer.
4. Starts `issue-tracker serve --addr 127.0.0.1:8787 --require-token`.
5. Connects Hermes, Codex, Claude Code, or another MCP client to `POST /mcp`.
6. The agent creates or updates an issue, submits `alignment.submit` with evidence and notes, and a separate human/reviewer records `alignment.decide`.
7. The user inspects `issue.get({"include_events": true})` or issue events to verify every mutation and review decision locally.

The demo moment should be: "I gave an agent a scoped token, it did work in an issue, submitted an alignment review with evidence, and a separate reviewer approved exactly what changed."

### Alignment scopes and surfaces

- `alignment:read`: discover/call `alignment.get` and read issue-attached alignment review state.
- `alignment:write`: discover/call `alignment.submit` and `alignment.decide`, or use the matching HTTP and CLI write operations.
- HTTP routes: `GET/PUT /api/v1/workspaces/{workspace}/issues/{issue_key}/alignment` and `POST /api/v1/workspaces/{workspace}/issues/{issue_key}/alignment/decision`.
- CLI commands: `issue-tracker alignment get`, `issue-tracker alignment submit`, and `issue-tracker alignment decide`.
- Guardrail: the actor that submitted a review cannot decide its own review.

## Why this has to be agent-native

Agent-native means agents are first-class product actors, not screen-scraping users:

- Actor identity and attribution are mandatory for mutations.
- Scopes are part of the happy path, not an enterprise add-on.
- CLI/API/MCP flows are more important than UI affordances.
- Event history is a core UX because humans need to audit autonomous work.
- Deterministic smoke tests matter because integrations are the product surface.

## Why this has to be MCP-native

MCP is the shortest path from "local server" to "agent can use this safely." If Issue Tracker exposes a high-quality MCP surface, agent harnesses can discover tools, call issue operations, and coordinate work without bespoke adapters.

The MCP interface should remain small, explicit, and permission-aware. The product should prefer a few reliable tools over a broad surface that makes scoped safety hard to reason about.

## Why this has to be local-first

Local-first is not nostalgia for desktop software. It is a product requirement for agent workflows:

- Agents often run beside a repo, inside a harness, or in ephemeral dev environments.
- Users need to inspect and back up state without a network dependency.
- A SQLite file is easy to copy, snapshot, diff indirectly through exports, and throw away during tests.
- Local tokens and scopes reduce blast radius compared with handing agents organization-wide SaaS credentials.

Hosted collaboration can exist later, but only after the local binary is excellent.

## Differentiation

Versus GitHub Issues / Linear / Jira:

- Local-first and single-binary.
- MCP-native rather than UI-first.
- Actor/token/scope model designed for automation.
- Append-only event trail as a first-class product invariant.
- No hosted account or workspace setup required for the core loop.

Versus generic task files:

- Queryable SQLite model.
- HTTP API and MCP interface.
- Authenticated actor attribution.
- Import/export path for interoperability.
- Link/comment/status primitives with an event log instead of ad-hoc text edits.

Versus agent memory systems:

- Structured issue/task domain rather than free-form memory.
- Operational audit trail rather than opaque recall.
- Shared coordination substrate rather than private context.
- Permissioned mutation rather than implicit trust.

## Non-goals for the v0.1 wedge

- Hosted SaaS control plane.
- Web UI.
- General-purpose Jira/Linear replacement.
- Organization-wide planning, roadmap, OKR, or reporting workflows.
- Multi-node sync.
- Free-form agent memory or knowledge-base storage.
- Complex workflow automation beyond issue/comment/label/link/status primitives.

These may become future layers. They should not block the five-minute local agent workflow.

## Product principles

- **Agent-native first:** optimize for CLI/API/MCP flows before UI workflows.
- **Safe autonomy:** every mutation needs a scoped identity.
- **Portable by default:** local state must be easy to copy, backup, import, and export.
- **Deterministic verification:** every advertised integration should have a smoke test.
- **No magic without audit:** if an agent changes state, the event log tells the story.
- **Small surface, high trust:** prefer fewer, well-scoped operations over broad ambiguous tools.

## Open questions

- What is the smallest MCP tool set that feels magical but safe?
- Should the first public integration target Hermes, Codex, Claude Code, or all three equally?
- What should the issue schema deliberately omit to stay agent-native and simple?
- How should conflict resolution work when multiple agents update the same issue?
- What export format best proves portability without turning into a sync product?
