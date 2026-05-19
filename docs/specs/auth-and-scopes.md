# Auth and Scopes

Issue Tracker's product promise depends on safe autonomy. Agents may mutate issues only through scoped, attributable identities. HTTP and MCP are separate transports, but they must share the same auth rules and failure semantics.

## Identity model

- Human users represent people.
- Actors represent entities that perform mutations: human, agent, service, or system.
- Tokens are issued to actors.
- Memberships define actor roles within workspaces/projects.
- A request is authorized by token validity, actor status, scope, role, workspace membership, and project allowlist.

## Token model

A token includes:

- actor id
- name
- token hash
- scopes
- optional project allowlist
- expiry/revocation metadata
- last-used metadata

Raw token values are sensitive and should only be shown once at creation time. API identity views and token summaries must never expose `token_hash`.

## Scope principles

- Read scopes must not mutate.
- Write scopes must not imply unrelated admin powers.
- Config/project/actor/token management is more privileged than issue/comment mutation.
- `external:write` is independent from `issue:update`; automation sync rights do not follow from general issue editing rights.
- `admin:all` is a local/owner-level superset and must not be delegable by a narrower token.
- Revoked tokens, expired tokens, invalid tokens, and disabled actors fail closed.
- Project allowlists apply before returning list pages, events, and prompt/tool context. Filtering after pagination can leak existence and produce empty/incorrect pages.

## Scope families

The authoritative validation list lives in `src/support.rs::valid_scope`:

- `issue:read`
- `issue:create`
- `issue:update`
- `issue:comment`
- `issue:status`
- `issue:assign`
- `issue:link`
- `issue:archive`
- `label:read`
- `label:manage`
- `project:read`
- `project:manage`
- `config:read`
- `config:write`
- `actor:read`
- `actor:manage`
- `token:manage`
- `import:run`
- `export:run`
- `event:read`
- `external:write`
- `alignment:read`
- `alignment:write`
- `admin:all`

Alignment scopes are issue-attached review scopes:

- `alignment:read` authorizes reading an issue's Agent Alignment Review over HTTP and MCP (`GET /api/v1/workspaces/{workspace}/issues/{issue_key}/alignment`, `alignment.get`). It does not imply submit or decision authority, and project allowlists still apply before a review is returned.
- `alignment:write` authorizes submitting/updating an issue's Agent Alignment Review and recording an independent review decision over HTTP and MCP (`PUT /api/v1/workspaces/{workspace}/issues/{issue_key}/alignment`, `POST /api/v1/workspaces/{workspace}/issues/{issue_key}/alignment/decision`, `alignment.submit`, `alignment.decide`). Submitters cannot decide their own review, and forbidden/self-approval decision attempts must not mutate review state or emit `alignment_review.decided` events.

## Transport requirements

- HTTP protected routes return `401 unauthorized` when no valid token is present.
- HTTP protected routes return `403 forbidden` when the token is valid but missing scope, role, active actor status, or project access.
- MCP returns JSON-RPC errors with the same product error codes in `error.data.code`.
- Disabled actors return `forbidden` with `reason: actor_inactive` and actor handle/status details.
- Revoked and expired tokens return `unauthorized`, not `forbidden`, because the credential is no longer valid.
- MCP tool metadata must include `_meta.requiredScope` for every listed tool. `actor.me` is the only current MCP tool intentionally exposed with `requiredScope: authenticated`, which means a valid token is required but no additional permission scope is needed.
- OpenAPI must document every HTTP route, method, and required scope/security state.

## Required negative tests

- No token cannot read protected data.
- Invalid token cannot read protected data.
- Read-only token cannot create/update/comment/status-change/archive/write external refs.
- `issue:update` cannot write external refs without `external:write`.
- `alignment:read` cannot submit/update or decide an alignment review.
- `alignment:write` cannot bypass project allowlists or approve/reject/request changes on the submitter's own review.
- Revoked token cannot read or mutate over HTTP or MCP.
- Expired token cannot read or mutate over HTTP or MCP.
- Disabled actor cannot read or mutate over HTTP or MCP, even if the token has the requested scope.
- Project allowlist prevents direct access outside the allowlist and filters list/event pages before pagination.
- Token manager cannot escalate beyond its own scopes/projects, create tokens for other actors, revoke other actors' tokens, or delegate `admin:all` unless it is an owner/system authority.
- Duplicate/conflicting failed mutations do not create phantom audit events.

## Current focused gaps

The acceptance suite covers the common issue lifecycle, token delegation, disabled/revoked/expired auth failures, MCP scope metadata, OpenAPI route coverage, allowlist filtering, external-write separation, Agent Alignment Review read/write scope enforcement plus self-approval protection, and duplicate-link/forbidden-alignment phantom-event protection. Remaining high-value gaps are direct forbidden-scope checks for HTTP-only administrative surfaces (`project:manage`, `actor:manage`, `label:manage`, `export:run`) and event assertions for actor/token/project/config mutations.

## Product invariant

There is no privileged remote interface. CLI bootstrap may create initial local state, but HTTP and MCP must enforce scopes consistently and preserve actor attribution for every accepted mutation.
