use super::*;

pub(crate) fn openapi_doc() -> Value {
    let mut paths = Map::new();
    paths.insert("/healthz".to_string(), json!({"get": public_op("Health")}));
    paths.insert("/readyz".to_string(), json!({"get": public_op("Ready")}));
    paths.insert(
        "/openapi.json".to_string(),
        json!({"get": public_op("OpenApiDocument")}),
    );
    paths.insert(
        "/api/v1/workspaces".to_string(),
        json!({
            "get": op(&["project:read"], "WorkspacePage", None, vec![], true),
            "post": op(&["project:manage"], "Workspace", Some("CreateWorkspaceInput"), vec![], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}".to_string(),
        json!({"get": op(&["project:read"], "Workspace", None, vec![path_param("workspace")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/projects".to_string(),
        json!({
            "get": op(&["project:read"], "ProjectPage", None, vec![path_param("workspace")], true),
            "post": op(&["project:manage"], "Project", Some("CreateProjectInput"), vec![path_param("workspace")], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/projects/{project_key}".to_string(),
        json!({
            "get": op(&["project:read"], "Project", None, vec![path_param("workspace"), path_param("project_key")], false),
            "patch": op(&["project:manage"], "Project", Some("UpdateProjectInput"), vec![path_param("workspace"), path_param("project_key")], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/projects/{project_key}/archive".to_string(),
        json!({"post": op(&["project:manage"], "Project", None, vec![path_param("workspace"), path_param("project_key")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/users".to_string(),
        json!({
            "get": op(&["actor:read"], "UserPage", None, vec![path_param("workspace")], true),
            "post": op(&["actor:manage"], "User", Some("CreateUserInput"), vec![path_param("workspace")], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/actors".to_string(),
        json!({
            "get": op(&["actor:read"], "ActorPage", None, vec![path_param("workspace")], true),
            "post": op(&["actor:manage"], "Actor", Some("CreateActorInput"), vec![path_param("workspace")], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues".to_string(),
        json!({
            "get": op(&["issue:read"], "IssuePage", None, vec![path_param("workspace")], true),
            "post": op(&["issue:create"], "Issue", Some("CreateIssueInput"), vec![path_param("workspace")], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}".to_string(),
        json!({
            "get": op(&["issue:read"], "Issue", None, vec![path_param("workspace"), path_param("issue_key")], false),
            "patch": op(&["issue:update"], "Issue", Some("UpdateIssueInput"), vec![path_param("workspace"), path_param("issue_key")], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/assign".to_string(),
        json!({"post": op(&["issue:assign"], "Issue", Some("AssignInput"), vec![path_param("workspace"), path_param("issue_key")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/status".to_string(),
        json!({"post": op(&["issue:status"], "Issue", Some("StatusInput"), vec![path_param("workspace"), path_param("issue_key")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/archive".to_string(),
        json!({"post": op(&["issue:archive"], "Issue", None, vec![path_param("workspace"), path_param("issue_key")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/external".to_string(),
        json!({"post": op(&["external:write"], "Issue", Some("ExternalInput"), vec![path_param("workspace"), path_param("issue_key")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/alignment".to_string(),
        json!({
            "get": op(&["alignment:read"], "AlignmentReview", None, vec![path_param("workspace"), path_param("issue_key")], false),
            "put": op(&["alignment:write"], "AlignmentReview", Some("AlignmentSubmitInput"), vec![path_param("workspace"), path_param("issue_key")], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/alignment/decision".to_string(),
        json!({"post": op(&["alignment:write"], "AlignmentReview", Some("AlignmentDecisionInput"), vec![path_param("workspace"), path_param("issue_key")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/comments".to_string(),
        json!({
            "get": op(&["issue:read"], "CommentPage", None, vec![path_param("workspace"), path_param("issue_key")], true),
            "post": op(&["issue:comment"], "Comment", Some("CommentInput"), vec![path_param("workspace"), path_param("issue_key")], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/comments/{comment_id}".to_string(),
        json!({"patch": op(&["issue:comment"], "Comment", Some("UpdateCommentInput"), vec![path_param("workspace"), path_param("comment_id")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/comments/{comment_id}/archive".to_string(),
        json!({"post": op(&["issue:comment"], "Comment", None, vec![path_param("workspace"), path_param("comment_id")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/labels".to_string(),
        json!({
            "get": op(&["label:read"], "LabelPage", None, vec![path_param("workspace")], true),
            "post": op(&["label:manage"], "Label", Some("LabelInput"), vec![path_param("workspace")], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/labels".to_string(),
        json!({"post": op(&["issue:update"], "Issue", Some("IssueLabelInput"), vec![path_param("workspace"), path_param("issue_key")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/labels/{label_name}".to_string(),
        json!({"delete": op(&["issue:update"], "Issue", None, vec![path_param("workspace"), path_param("issue_key"), path_param("label_name")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/links".to_string(),
        json!({
            "get": op(&["issue:read"], "LinkList", None, vec![path_param("workspace"), path_param("issue_key")], false),
            "post": op(&["issue:link"], "Link", Some("LinkInput"), vec![path_param("workspace"), path_param("issue_key")], false)
        }),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/actors/{handle}".to_string(),
        json!({"get": op(&["actor:read"], "Actor", None, vec![path_param("workspace"), path_param("handle")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/actors/{handle}/disable".to_string(),
        json!({"post": op(&["actor:manage"], "Actor", None, vec![path_param("workspace"), path_param("handle")], false)}),
    );
    paths.insert(
        "/api/v1/auth/me".to_string(),
        json!({"get": op(&[], "CurrentIdentity", None, vec![], false)}),
    );
    paths.insert(
        "/api/v1/tokens".to_string(),
        json!({
            "get": op(&["token:manage"], "TokenPage", None, vec![], true),
            "post": op(&["token:manage"], "CreatedToken", Some("CreateTokenInput"), vec![], false)
        }),
    );
    paths.insert(
        "/api/v1/tokens/{token_id}/revoke".to_string(),
        json!({"post": op(&["token:manage"], "Token", None, vec![path_param("token_id")], false)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/events".to_string(),
        json!({"get": op(&["event:read"], "EventPage", None, vec![path_param("workspace")], true)}),
    );
    paths.insert(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/events".to_string(),
        json!({"get": op(&["event:read"], "EventPage", None, vec![path_param("workspace"), path_param("issue_key")], true)}),
    );
    paths.insert(
        "/api/v1/config".to_string(),
        json!({"get": op(&["config:read"], "Config", None, vec![], false)}),
    );
    paths.insert(
        "/api/v1/config/validate".to_string(),
        json!({"post": op(&["config:read"], "ValidationReport", Some("Config"), vec![], false)}),
    );
    paths.insert(
        "/api/v1/config/apply".to_string(),
        json!({"post": op(&["config:write"], "ApplyConfigInput", Some("ApplyConfigInput"), vec![], false)}),
    );
    paths.insert(
        "/api/v1/import/preview".to_string(),
        json!({"post": op(&["import:run"], "ImportReport", Some("ImportInput"), vec![], false)}),
    );
    paths.insert(
        "/api/v1/import/run".to_string(),
        json!({"post": op(&["import:run"], "ImportReport", Some("ImportInput"), vec![], false)}),
    );
    paths.insert(
        "/api/v1/export/issuepack".to_string(),
        json!({"post": op(&["export:run"], "ExportReport", Some("ExportInput"), vec![], false)}),
    );
    paths.insert(
        "/api/v1/export/jsonl".to_string(),
        json!({"post": op(&["export:run"], "ExportReport", Some("ExportInput"), vec![], false)}),
    );

    json!({
        "openapi": "3.1.0",
        "info": {"title": "issue-tracker", "version": "0.1.0"},
        "paths": paths,
        "components": {
            "securitySchemes": {
                "bearerAuth": {"type": "http", "scheme": "bearer"}
            },
            "schemas": schemas()
        },
        "security": [{"bearerAuth": []}]
    })
}

fn public_op(response_schema: &str) -> Value {
    let mut operation = op(&[], response_schema, None, vec![], false);
    if let Value::Object(ref mut object) = operation {
        object.insert("security".to_string(), json!([]));
    }
    operation
}

fn op(
    scopes: &[&str],
    response_schema: &str,
    request_schema: Option<&str>,
    mut parameters: Vec<Value>,
    include_list_query: bool,
) -> Value {
    if include_list_query {
        parameters.extend(list_query_params());
    }
    let mut operation = Map::new();
    operation.insert(
        "responses".to_string(),
        json!({
            "200": json_response("OK", response_schema),
            "400": error_response("Bad Request"),
            "401": error_response("Unauthorized"),
            "403": error_response("Forbidden"),
            "404": error_response("Not Found"),
            "409": error_response("Conflict"),
            "422": error_response("Validation Error"),
            "500": error_response("Storage Error")
        }),
    );
    operation.insert("x-issue-tracker-required-scopes".to_string(), json!(scopes));
    if !parameters.is_empty() {
        operation.insert("parameters".to_string(), Value::Array(parameters));
    }
    if let Some(schema) = request_schema {
        operation.insert(
            "requestBody".to_string(),
            json!({
                "required": true,
                "content": {"application/json": {"schema": schema_ref(schema)}}
            }),
        );
    }
    Value::Object(operation)
}

fn json_response(description: &str, schema: &str) -> Value {
    json!({
        "description": description,
        "content": {"application/json": {"schema": schema_ref(schema)}}
    })
}

fn error_response(description: &str) -> Value {
    json!({
        "description": description,
        "content": {"application/json": {"schema": schema_ref("ErrorResponse")}}
    })
}

fn schema_ref(name: &str) -> Value {
    json!({"$ref": format!("#/components/schemas/{name}")})
}

fn path_param(name: &str) -> Value {
    json!({
        "name": name,
        "in": "path",
        "required": true,
        "schema": {"type": "string"}
    })
}

fn query_param(name: &str, schema: Value) -> Value {
    json!({
        "name": name,
        "in": "query",
        "required": false,
        "schema": schema
    })
}

fn list_query_params() -> Vec<Value> {
    vec![
        query_param(
            "limit",
            json!({"type": "integer", "minimum": 1, "maximum": 100, "default": 50}),
        ),
        query_param("cursor", json!({"type": "string"})),
        query_param("q", json!({"type": "string"})),
        query_param("project", json!({"type": "string"})),
        query_param("status", json!({"type": "string"})),
        query_param("label", json!({"type": "string"})),
        query_param("assignee", json!({"type": "string"})),
        query_param("reporter", json!({"type": "string"})),
        query_param("priority", json!({"type": "string"})),
        query_param("archived", json!({"type": "boolean"})),
        query_param(
            "sort",
            json!({"type": "string", "enum": ["created_desc", "created_asc", "updated_desc", "updated_asc", "priority_asc", "priority_desc", "key_asc", "key_desc"]}),
        ),
    ]
}

fn page_schema(item: &str) -> Value {
    json!({
        "type": "object",
        "required": ["items", "next_cursor"],
        "properties": {
            "items": {"type": "array", "items": schema_ref(item)},
            "next_cursor": {"type": ["string", "null"]}
        }
    })
}

fn schemas() -> Value {
    json!({
        "ErrorResponse": {
            "type": "object",
            "required": ["error"],
            "properties": {
                "error": {
                    "type": "object",
                    "required": ["code", "message", "details"],
                    "properties": {
                        "code": {"type": "string"},
                        "message": {"type": "string"},
                        "details": {"type": "object"}
                    }
                }
            }
        },
        "Health": {"type": "object", "properties": {"ok": {"type": "boolean"}}},
        "Ready": {"type": "object", "properties": {"ready": {"type": "boolean"}, "workspace": {"type": "string"}}},
        "OpenApiDocument": {"type": "object", "additionalProperties": true},
        "Workspace": {"type": "object", "properties": {"id": {"type": "string"}, "name": {"type": "string"}, "default_project": {"type": ["string", "null"]}}},
        "CurrentIdentity": {"type": "object", "properties": {"actor": schema_ref("CurrentActor"), "token": schema_ref("CurrentToken"), "workspace": schema_ref("Workspace")}},
        "CurrentActor": {"type": "object", "properties": {"id": {"type": "string"}, "handle": {"type": "string"}, "display_name": {"type": "string"}, "kind": {"type": "string"}, "status": {"type": "string"}}},
        "CurrentToken": {"type": "object", "properties": {"id": {"type": "string"}, "name": {"type": "string"}, "scopes": {"type": "array", "items": {"type": "string"}}, "project_allowlist": {"type": "array", "items": {"type": "string"}}, "expires_at": {"type": ["string", "null"]}, "revoked_at": {"type": ["string", "null"]}, "last_used_at": {"type": ["string", "null"]}}},
        "ActorLite": {"type": "object", "properties": {"handle": {"type": "string"}, "display_name": {"type": "string"}}},
        "UserLite": {"type": "object", "properties": {"handle": {"type": "string"}, "display_name": {"type": "string"}}},
        "User": {"type": "object", "properties": {"id": {"type": "string"}, "handle": {"type": "string"}, "display_name": {"type": "string"}, "status": {"type": "string"}, "created_at": {"type": "string"}, "updated_at": {"type": "string"}, "metadata": {"type": "object"}}},
        "Actor": {"type": "object", "properties": {"id": {"type": "string"}, "kind": {"type": "string"}, "handle": {"type": "string"}, "display_name": {"type": "string"}, "user": {"oneOf": [schema_ref("UserLite"), {"type": "null"}]}, "status": {"type": "string"}, "created_at": {"type": "string"}, "updated_at": {"type": "string"}, "metadata": {"type": "object"}}},
        "Token": {"type": "object", "properties": {"id": {"type": "string"}, "actor": schema_ref("ActorLite"), "name": {"type": "string"}, "scopes": {"type": "array", "items": {"type": "string"}}, "project_allowlist": {"type": "array", "items": {"type": "string"}}, "created_at": {"type": "string"}, "expires_at": {"type": ["string", "null"]}, "last_used_at": {"type": ["string", "null"]}, "revoked_at": {"type": ["string", "null"]}}},
        "CreatedToken": {"type": "object", "properties": {"token": {"type": "string"}, "token_summary": schema_ref("Token"), "actor": schema_ref("ActorLite")}},
        "Project": {"type": "object", "properties": {"id": {"type": "string"}, "key": {"type": "string"}, "name": {"type": "string"}, "status": {"type": "string"}, "next_issue_number": {"type": "integer"}, "created_at": {"type": "string"}, "updated_at": {"type": "string"}, "metadata": {"type": "object"}}},
        "Issue": {"type": "object", "required": ["id", "key", "project", "number", "title", "status", "created_at", "updated_at"], "properties": {"id": {"type": "string"}, "key": {"type": "string"}, "project": {"type": "string"}, "number": {"type": "integer"}, "title": {"type": "string"}, "body": {"type": "string"}, "status": {"type": "string"}, "priority": {"type": ["string", "null"]}, "labels": {"type": "array", "items": {"type": "string"}}, "assignee": {"oneOf": [schema_ref("UserLite"), {"type": "null"}]}, "reporter": {"oneOf": [schema_ref("ActorLite"), {"type": "null"}]}, "external": {"type": "object"}, "metadata": {"type": "object"}, "created_at": {"type": "string"}, "updated_at": {"type": "string"}, "closed_at": {"type": ["string", "null"]}, "archived_at": {"type": ["string", "null"]}}},
        "Comment": {"type": "object", "properties": {"id": {"type": "string"}, "issue_key": {"type": "string"}, "author": schema_ref("ActorLite"), "body": {"type": "string"}, "created_at": {"type": "string"}, "updated_at": {"type": ["string", "null"]}, "archived_at": {"type": ["string", "null"]}, "metadata": {"type": "object"}, "external": {"type": "object"}}},
        "AlignmentReview": {"type": "object", "required": ["id", "issue_key", "status", "summary", "evidence", "notes", "submitted_by", "submitted_at", "updated_at", "metadata"], "properties": {"id": {"type": "string"}, "issue_key": {"type": "string"}, "status": {"type": "string", "enum": ["submitted", "approved", "changes_requested", "rejected", "needs_review"]}, "summary": {"type": "string"}, "evidence": {"type": "object"}, "notes": {"type": "object"}, "decision": {"type": ["string", "null"], "enum": ["approved", "changes_requested", "rejected", "needs_review", null]}, "rationale": {"type": ["string", "null"]}, "submitted_by": schema_ref("ActorLite"), "decided_by": {"oneOf": [schema_ref("ActorLite"), {"type": "null"}]}, "submitted_at": {"type": "string"}, "updated_at": {"type": "string"}, "decided_at": {"type": ["string", "null"]}, "metadata": {"type": "object"}}},
        "Event": {"type": "object", "properties": {"id": {"type": "string"}, "project": {"type": ["string", "null"]}, "entity_type": {"type": "string"}, "entity_id": {"type": "string"}, "issue_key": {"type": ["string", "null"]}, "actor": schema_ref("ActorLite"), "action": {"type": "string"}, "payload": {"type": "object"}, "created_at": {"type": "string"}, "request_id": {"type": ["string", "null"]}, "external": {"type": "object"}}},
        "Label": {"type": "object", "properties": {"id": {"type": "string"}, "name": {"type": "string"}, "color": {"type": ["string", "null"]}, "description": {"type": ["string", "null"]}, "created_at": {"type": "string"}, "updated_at": {"type": "string"}, "metadata": {"type": "object"}}},
        "Link": {"type": "object", "properties": {"id": {"type": "string"}, "source": {"type": "string"}, "target": {"type": "string"}, "link_type": {"type": "string"}, "created_at": {"type": "string"}, "created_by": schema_ref("ActorLite"), "metadata": {"type": "object"}}},
        "IssuePage": page_schema("Issue"),
        "WorkspacePage": page_schema("Workspace"),
        "UserPage": page_schema("User"),
        "ProjectPage": page_schema("Project"),
        "ActorPage": page_schema("Actor"),
        "TokenPage": page_schema("Token"),
        "CommentPage": page_schema("Comment"),
        "EventPage": page_schema("Event"),
        "LabelPage": page_schema("Label"),
        "LinkList": {"type": "array", "items": schema_ref("Link")},
        "CreateIssueInput": {"type": "object", "required": ["title"], "properties": {"project": {"type": ["string", "null"]}, "title": {"type": "string"}, "body": {"type": "string", "default": ""}, "priority": {"type": ["string", "null"]}, "labels": {"type": "array", "items": {"type": "string"}, "default": []}, "assignee": {"type": ["string", "null"]}, "metadata": {"type": "object"}, "external": {"type": "object"}}},
        "UpdateIssueInput": {"type": "object", "properties": {"title": {"type": "string"}, "body": {"type": "string"}, "priority": {"oneOf": [{"type": "string"}, {"type": "null"}]}, "assignee": {"oneOf": [{"type": "string"}, {"type": "null"}]}, "metadata": {"type": "object"}}},
        "StatusInput": {"type": "object", "required": ["status"], "properties": {"status": {"type": "string"}, "reason": {"type": ["string", "null"]}}},
        "AssignInput": {"type": "object", "properties": {"assignee": {"type": ["string", "null"]}}},
        "CommentInput": {"type": "object", "required": ["body"], "properties": {"body": {"type": "string"}, "metadata": {"type": "object"}, "external": {"type": "object"}}},
        "UpdateCommentInput": {"type": "object", "required": ["body"], "properties": {"body": {"type": "string"}}},
        "LabelInput": {"type": "object", "required": ["name"], "properties": {"name": {"type": "string"}, "color": {"type": ["string", "null"]}, "description": {"type": ["string", "null"]}}},
        "IssueLabelInput": {"type": "object", "required": ["label"], "properties": {"label": {"type": "string"}}},
        "LinkInput": {"type": "object", "required": ["target", "link_type"], "properties": {"target": {"type": "string"}, "link_type": {"type": "string", "enum": ["blocks", "relates_to", "duplicate_of", "split_from"]}, "metadata": {"type": "object"}}},
        "ExternalInput": {"type": "object", "additionalProperties": true},
        "AlignmentSubmitInput": {"type": "object", "required": ["summary"], "properties": {"summary": {"type": "string"}, "evidence": {"type": "object", "default": {}}, "notes": {"type": "object", "default": {}}, "metadata": {"type": "object", "default": {}}}},
        "AlignmentDecisionInput": {"type": "object", "required": ["decision"], "properties": {"decision": {"type": "string", "enum": ["approved", "changes_requested", "rejected", "needs_review"]}, "rationale": {"type": ["string", "null"]}, "metadata": {"type": "object", "default": {}}}},
        "CreateActorInput": {"type": "object", "required": ["kind", "handle", "display_name"], "properties": {"kind": {"type": "string", "enum": ["human", "agent", "service", "system"]}, "handle": {"type": "string"}, "display_name": {"type": "string"}, "user": {"type": ["string", "null"]}, "workspace": {"type": ["string", "null"]}, "metadata": {"type": "object"}}},
        "CreateUserInput": {"type": "object", "required": ["handle", "display_name"], "properties": {"handle": {"type": "string"}, "display_name": {"type": "string"}, "workspace": {"type": ["string", "null"]}}},
        "CreateWorkspaceInput": {"type": "object", "required": ["name"], "properties": {"name": {"type": "string"}, "project": {"type": "string", "default": "CORE"}}},
        "CreateProjectInput": {"type": "object", "required": ["key", "name"], "properties": {"key": {"type": "string"}, "name": {"type": "string"}, "status": {"type": "string", "default": "active"}, "metadata": {"type": "object"}}},
        "UpdateProjectInput": {"type": "object", "properties": {"name": {"type": "string"}, "status": {"type": "string"}, "metadata": {"type": "object"}}},
        "CreateTokenInput": {"type": "object", "required": ["actor", "name", "scopes"], "properties": {"actor": {"type": "string"}, "name": {"type": "string"}, "scopes": {"type": "array", "items": {"type": "string"}}, "projects": {"type": "array", "items": {"type": "string"}}, "expires_in": {"type": ["string", "null"]}}},
        "Config": {"type": "object", "additionalProperties": true},
        "ApplyConfigInput": {"type": "object", "properties": {"dry_run": {"type": "boolean"}, "config": schema_ref("Config")}},
        "ValidationReport": {"type": "object", "properties": {"valid": {"type": "boolean"}, "errors": {"type": "array", "items": {"type": "object"}}}},
        "ImportInput": {"type": "object", "required": ["items"], "properties": {"items": {"type": "array", "items": schema_ref("CreateIssueInput"), "minItems": 1}}},
        "ImportReport": {"type": "object", "properties": {"valid": {"type": "boolean"}, "count": {"type": "integer"}, "created": {"type": "integer"}, "errors": {"type": "array", "items": {"type": "object"}}}},
        "ExportInput": {"type": "object", "additionalProperties": true},
        "ExportReport": {"type": "object", "additionalProperties": true},
        "PaginationQuery": {"type": "object", "properties": {"limit": {"type": "integer", "minimum": 1, "maximum": 100, "default": 50}, "cursor": {"type": "string"}, "sort": {"type": "string"}}},
        "Page": {"type": "object", "properties": {"items": {"type": "array"}, "next_cursor": {"type": ["string", "null"]}}}
    })
}
