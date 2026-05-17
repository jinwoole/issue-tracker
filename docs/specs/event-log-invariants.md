# Event Log Invariants

Issue Tracker uses events as the audit trail for agent and automation activity. The event log is product surface: users and agents rely on it to answer who changed what, when, and under which automation identity.

## Storage table

The `events` table records:

- `event_id`
- `workspace_id`
- optional `project_id`
- `entity_type`
- `entity_id`
- optional `issue_id`
- `actor_id`
- `action`
- `payload_json`
- `created_at`
- optional `request_id`
- optional `external_json`

## Invariants

- Every user/agent-visible accepted mutation emits an event in the same transaction as the state change.
- Failed validation, authorization, conflict, or storage-rolled-back mutations must not create product mutation events.
- Events are append-only. Do not update historical events as a way to change product state.
- Events must identify the actor responsible for the mutation. System/bootstrap work should use the system actor, not an anonymous placeholder.
- Events should include enough payload to reconstruct what changed at a product level without storing raw credentials or secrets.
- HTTP and MCP mutations must produce equivalent event semantics for shared operations.
- Import operations should preserve external identity in `external_json` rather than overwriting local audit facts.
- Project allowlists must filter event reads before pagination and must not leak disallowed project events through workspace-wide feeds.

## Mutation actions currently emitted

Observed `record_event_*` action families in `src/lib.rs`:

- Project/config/bootstrap: `project.created`, `project.updated`, `project.archived`, `config.applied`
- User/actor/membership/token: `user.created`, `user.disabled`, `actor.created`, `actor.disabled`, `membership.created`, `membership.updated`, `token.created`, `token.revoked`
- Issue lifecycle: `issue.created`, `issue.updated`, `issue.status_changed`, `issue.archived`, `issue.external_updated`
- Comments: `comment.created`, `comment.updated`, `comment.archived`
- Labels/links: `label.created`, `issue.labeled`, `issue.unlabeled`, `issue.linked`
- Import: `import.completed`

## Required checks

- Creating an issue emits an `issue.created` event with actor, project, issue key, request id, and external metadata when supplied.
- Updating status emits `issue.status_changed`.
- Adding/updating/archiving a comment emits the corresponding comment event.
- Label/link mutations emit events, and duplicate/conflicting link attempts do not create phantom `issue.linked` events.
- External sync writes emit `issue.external_updated` only when `external:write` authorization succeeds.
- Config changes emit `config.applied` without exposing raw secrets.
- Token create/revoke, actor disable, project update/archive, and import completion emit management events.
- Failed unauthorized/forbidden attempts do not create mutation events.
- Import failures roll back both state and events.
- Workspace and issue event listings respect project allowlists.

## Current focused gaps

Acceptance tests already cover issue creation/status/comment/link/external/import event behavior, project allowlist filtering, pagination-before-filtering, and duplicate-link no-phantom-event behavior. Remaining gaps worth closing next:

- Assert `token.created` and `token.revoked` events in token-management acceptance coverage.
- Assert `actor.disabled` and membership events in actor-management coverage.
- Assert `project.updated`/`project.archived` and `config.applied` events in project/config coverage.
- Add a negative event check for at least one forbidden admin mutation, not only duplicate link and import rollback cases.

## Design note

The event log is not an implementation detail. Agent users need to know why state changed, who changed it, and which automation identity was responsible.
