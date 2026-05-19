# Permission Matrix

This matrix is the review checklist for HTTP and MCP authorization. Keep it aligned with `src/support.rs::valid_scope`, route requirements in `src/http.rs`, MCP tool metadata in `src/mcp.rs`, and acceptance coverage in `tests/acceptance.rs`.

## Scope-to-surface matrix

| Scope | HTTP surface | MCP surface | Required negative / boundary coverage | Current acceptance coverage |
| --- | --- | --- | --- | --- |
| `issue:read` | List/get issues, list comments, list labels on issue, list links, search-backed issue reads | `issue.search`, `issue.get` | No token / invalid token rejected; project allowlist blocks reads outside allowed project | `http_issue_flow_enforces_bearer_auth_and_records_events`, `authz_enforces_roles_project_allowlists_and_disabled_actors`, `allowlist_filtering_happens_before_pagination`, `serve_exposes_http_mcp_and_returns_json_rpc_errors` |
| `issue:create` | Create issue | `issue.create` | Read-only token cannot create; role must allow create; project allowlist applies to requested/default project | `http_issue_flow_enforces_bearer_auth_and_records_events`, `authz_enforces_roles_project_allowlists_and_disabled_actors`, `serve_exposes_http_mcp_and_returns_json_rpc_errors` |
| `issue:update` | Patch issue fields; add/remove labels | `issue.update` | Does not imply `external:write`, `issue:status`, `issue:comment`, or `issue:archive` | `external_updates_require_external_scope_not_issue_update_scope`, `serve_exposes_http_mcp_and_returns_json_rpc_errors` |
| `issue:comment` | Create/update/archive comments | `issue.comment` | Comment project authorization must match issue/comment project; cannot update/archive comments with read-only token | `comment_mutations_enforce_comment_project_authorization`, `http_issue_flow_enforces_bearer_auth_and_records_events`, `serve_exposes_http_mcp_and_returns_json_rpc_errors` |
| `issue:status` | Change issue status | `issue.change_status` | Comment/update/create scopes do not imply status transitions | `http_issue_flow_enforces_bearer_auth_and_records_events`, `serve_exposes_http_mcp_and_returns_json_rpc_errors` |
| `issue:assign` | Assign issue | none | Assignment target must exist and be active; issue update/comment scopes do not imply assignment | `http_issue_flow_enforces_bearer_auth_and_records_events` covers missing/disabled assignee; direct forbidden-scope coverage remains a gap |
| `issue:link` | Create issue link | none | Duplicate link conflict must not write phantom event | `duplicate_issue_link_does_not_record_phantom_event` |
| `issue:archive` | Archive issue | none | `issue:update` must not archive | `serve_exposes_http_mcp_and_returns_json_rpc_errors`, `comment_mutations_enforce_comment_project_authorization` |
| `label:read` | List workspace labels, list issue labels | none | Project allowlist applies when labels are issue-scoped | Covered indirectly by issue flow; direct forbidden-scope coverage remains a gap |
| `label:manage` | Create label | none | Issue update must not create global labels | Covered indirectly by label mutation flow; direct forbidden-scope coverage remains a gap |
| `project:read` | List/get projects, list workspace projects | prompt completion context | Project allowlist filters project listing | `serve_exposes_http_mcp_and_returns_json_rpc_errors`, `openapi_documents_real_methods_and_scopes` |
| `project:manage` | Create/update/archive project | none | `project:read` must not manage projects; archived/default boundaries should be explicit | HTTP route scope is documented; focused forbidden-scope test remains a gap |
| `config:read` | Get/validate config | prompt completion context | No token rejected; `config:read` must not apply config | Covered by scope metadata/OpenAPI; focused forbidden-scope test remains a gap |
| `config:write` | Apply config | none | `config:write` is privileged and should not be delegated by a narrower issuer | `http_token_management_is_limited_to_self_and_cannot_escalate` covers token delegation denial |
| `actor:read` | List/get users and actors | prompt completion context | Actor reads require active token and workspace membership | Covered by scope metadata/OpenAPI; focused forbidden-scope test remains a gap |
| `actor:manage` | Create/disable actors/users/memberships | none | Actor management should not be available through issue or token scopes | `http_token_management_is_limited_to_self_and_cannot_escalate` covers token delegation; direct endpoint forbidden-scope test remains a gap |
| `token:manage` | List/create/revoke tokens | none | Issuer cannot escalate scopes/projects, create tokens for other actors, revoke others without owner/system authority, or delegate `admin:all` | `http_token_management_is_limited_to_self_and_cannot_escalate` |
| `import:run` | Import preview/run | none | Failed import rolls back DB writes and events | `invalid_cursor_sort_and_import_payloads_fail_loudly`, `import_run_rolls_back_database_errors` |
| `export:run` | Export issuepack/jsonl | none | Export must respect project allowlists | Route scope is documented; focused allowlist/forbidden export coverage remains a gap |
| `event:read` | List workspace/issue events | `issue.get` with `include_events: true`; `issue-tracker://issue/{key}/events` resource; prompt completion context | Project allowlist filters before pagination; forbidden without event scope; no phantom events on failed mutations. Sprint 002 has no separate `issue.events` MCP tool. | `event_listing_respects_project_allowlists`, `allowlist_filtering_happens_before_pagination`, `duplicate_issue_link_does_not_record_phantom_event`, `serve_exposes_http_mcp_and_returns_json_rpc_errors` |
| `external:write` | Update issue external refs | `issue.set_external` | `issue:update` must not write external refs; URL/ref validation failures should not mutate | `external_updates_require_external_scope_not_issue_update_scope`, `invalid_cursor_sort_and_import_payloads_fail_loudly`, `serve_exposes_http_mcp_and_returns_json_rpc_errors` |
| `alignment:read` | Get issue alignment review | `alignment.get` | Does not imply submit/decide; issue project allowlist still applies before the review is returned | `alignment_review_flow_enforces_scopes_self_approval_and_mcp_visibility` |
| `alignment:write` | Submit/update issue alignment review; decide submitted alignment review | `alignment.submit`, `alignment.decide` | Submitter cannot approve/reject/request changes on their own review; read-only token cannot submit or decide; forbidden/self-approval decisions must not mutate review state or emit decision events | `alignment_review_flow_enforces_scopes_self_approval_and_mcp_visibility` |
| `admin:all` | Superset authorization for privileged local/owner flows | none | Must not be delegable by non-owner token; should still preserve attribution | `http_token_management_is_limited_to_self_and_cannot_escalate` |

## Cross-cutting cases

| Case | Expected behavior | Current coverage |
| --- | --- | --- |
| Anonymous request | Protected HTTP returns `401 unauthorized`; protected MCP returns JSON-RPC `unauthorized` | HTTP issue list and MCP initialization coverage in acceptance tests |
| Invalid token | Rejected as `unauthorized` before scope checks | Covered through token failure tests and MCP/HTTP auth paths |
| Revoked token | Rejected as `unauthorized` across HTTP/MCP | `http_mcp_rejects_disabled_revoked_and_expired_tokens` |
| Expired token | Rejected as `unauthorized` across HTTP/MCP | `http_mcp_rejects_disabled_revoked_and_expired_tokens` |
| Disabled actor | Rejected as `forbidden` with `actor_inactive` details across HTTP/MCP | `authz_enforces_roles_project_allowlists_and_disabled_actors`, `http_mcp_rejects_disabled_revoked_and_expired_tokens` |
| Project allowlist | Blocks direct access outside allowed projects and filters list/event pages before pagination | `authz_enforces_roles_project_allowlists_and_disabled_actors`, `event_listing_respects_project_allowlists`, `allowlist_filtering_happens_before_pagination` |
| HTTP/MCP consistency | MCP tool list exposes `_meta.requiredScope`; MCP calls enforce the same scopes as HTTP for shared operations | `serve_exposes_http_mcp_and_returns_json_rpc_errors` |
| OpenAPI consistency | Every Axum route is documented with real method and required scopes/security state | `openapi_documents_real_methods_and_scopes`, `source_route_parser_covers_expected_public_routes` |
| Alignment self-approval invariant | The actor that submitted an alignment review cannot decide that same review, even with `alignment:write` | `alignment_review_flow_enforces_scopes_self_approval_and_mcp_visibility` |
| Forbidden mutation no-event invariant | Any forbidden or validation-failed mutation must leave domain state unchanged and must not append success events; alignment decision failures must not emit `alignment_review.decided` | `duplicate_issue_link_does_not_record_phantom_event`, `external_updates_require_external_scope_not_issue_update_scope`, `alignment_review_flow_enforces_scopes_self_approval_and_mcp_visibility` |

## Current review gaps

- Add focused forbidden-scope tests for less-traveled HTTP-only scopes: `issue:assign`, `label:read`, `label:manage`, `project:manage`, `config:read`, `actor:read`, `actor:manage`, and `export:run`.
- Add export allowlist tests proving `export:run` cannot export projects outside the token allowlist.
- Add event assertions for actor/token/project/config management mutations, not just issue/comment/link/import flows.
- Keep route/OpenAPI/MCP metadata tests in the acceptance suite so new routes cannot silently ship without documented auth requirements.

## Rule

If a new scope, route, or MCP tool is added, update this matrix and add either direct acceptance coverage or an explicit gap row in the same change.
