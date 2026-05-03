use super::*;

pub(crate) fn openapi_doc() -> Value {
    let mut paths = Map::new();
    paths.insert(
        "/healthz".to_string(),
        json!({"get": openapi_op::<&str>(&[])}),
    );
    paths.insert(
        "/readyz".to_string(),
        json!({"get": openapi_op::<&str>(&[])}),
    );
    paths.insert(
        "/api/v1/workspace".to_string(),
        json!({"get": openapi_op(&["project:read"])}),
    );
    paths.insert(
        "/api/v1/projects".to_string(),
        json!({"get": openapi_op(&["project:read"]), "post": openapi_op(&["project:manage"])}),
    );
    paths.insert(
        "/api/v1/projects/{project_key}".to_string(),
        json!({"get": openapi_op(&["project:read"]), "patch": openapi_op(&["project:manage"])}),
    );
    paths.insert(
        "/api/v1/projects/{project_key}/archive".to_string(),
        json!({"post": openapi_op(&["project:manage"])}),
    );
    paths.insert(
        "/api/v1/issues".to_string(),
        json!({"get": openapi_op(&["issue:read"]), "post": openapi_op(&["issue:create"])}),
    );
    paths.insert(
        "/api/v1/issues/{issue_key}".to_string(),
        json!({"get": openapi_op(&["issue:read"]), "patch": openapi_op(&["issue:update"])}),
    );
    paths.insert(
        "/api/v1/issues/{issue_key}/status".to_string(),
        json!({"post": openapi_op(&["issue:status"])}),
    );
    paths.insert(
        "/api/v1/issues/{issue_key}/assign".to_string(),
        json!({"post": openapi_op(&["issue:assign"])}),
    );
    paths.insert(
        "/api/v1/issues/{issue_key}/archive".to_string(),
        json!({"post": openapi_op(&["issue:archive"])}),
    );
    paths.insert(
        "/api/v1/issues/{issue_key}/external".to_string(),
        json!({"post": openapi_op(&["external:write"])}),
    );
    paths.insert(
        "/api/v1/issues/{issue_key}/comments".to_string(),
        json!({"get": openapi_op(&["issue:read"]), "post": openapi_op(&["issue:comment"])}),
    );
    paths.insert(
        "/api/v1/comments/{comment_id}".to_string(),
        json!({"patch": openapi_op(&["issue:comment"])}),
    );
    paths.insert(
        "/api/v1/comments/{comment_id}/archive".to_string(),
        json!({"post": openapi_op(&["issue:comment"])}),
    );
    paths.insert(
        "/api/v1/labels".to_string(),
        json!({"get": openapi_op(&["label:read"]), "post": openapi_op(&["label:manage"])}),
    );
    paths.insert(
        "/api/v1/issues/{issue_key}/labels".to_string(),
        json!({"post": openapi_op(&["issue:update"])}),
    );
    paths.insert(
        "/api/v1/issues/{issue_key}/labels/{label_name}".to_string(),
        json!({"delete": openapi_op(&["issue:update"])}),
    );
    paths.insert(
        "/api/v1/issues/{issue_key}/links".to_string(),
        json!({"get": openapi_op(&["issue:read"]), "post": openapi_op(&["issue:link"])}),
    );
    paths.insert(
        "/api/v1/actors".to_string(),
        json!({"get": openapi_op(&["actor:read"]), "post": openapi_op(&["actor:manage"])}),
    );
    paths.insert(
        "/api/v1/actors/{handle}".to_string(),
        json!({"get": openapi_op(&["actor:read"])}),
    );
    paths.insert(
        "/api/v1/actors/{handle}/disable".to_string(),
        json!({"post": openapi_op(&["actor:manage"])}),
    );
    paths.insert(
        "/api/v1/tokens".to_string(),
        json!({"get": openapi_op(&["token:manage"]), "post": openapi_op(&["token:manage"])}),
    );
    paths.insert(
        "/api/v1/tokens/{token_id}/revoke".to_string(),
        json!({"post": openapi_op(&["token:manage"])}),
    );
    paths.insert(
        "/api/v1/events".to_string(),
        json!({"get": openapi_op(&["event:read"])}),
    );
    paths.insert(
        "/api/v1/issues/{issue_key}/events".to_string(),
        json!({"get": openapi_op(&["event:read"])}),
    );
    paths.insert(
        "/api/v1/config".to_string(),
        json!({"get": openapi_op(&["config:read"])}),
    );
    paths.insert(
        "/api/v1/config/validate".to_string(),
        json!({"post": openapi_op(&["config:read"])}),
    );
    paths.insert(
        "/api/v1/config/apply".to_string(),
        json!({"post": openapi_op(&["config:write"])}),
    );
    paths.insert(
        "/api/v1/import/preview".to_string(),
        json!({"post": openapi_op(&["import:run"])}),
    );
    paths.insert(
        "/api/v1/import/run".to_string(),
        json!({"post": openapi_op(&["import:run"])}),
    );
    paths.insert(
        "/api/v1/export/issuepack".to_string(),
        json!({"post": openapi_op(&["export:run"])}),
    );
    paths.insert(
        "/api/v1/export/jsonl".to_string(),
        json!({"post": openapi_op(&["export:run"])}),
    );
    json!({
        "openapi": "3.1.0",
        "info": {"title": "issue-tracker", "version": "0.1.0"},
        "paths": paths,
        "components": {
            "securitySchemes": {
                "bearerAuth": {"type": "http", "scheme": "bearer"}
            },
            "schemas": {
                "ErrorResponse": {
                    "type": "object",
                    "properties": {
                        "error": {"type": "object"}
                    }
                },
                "Issue": {
                    "type": "object",
                    "required": ["id", "key", "project", "number", "title", "status", "created_at", "updated_at"],
                    "properties": {
                        "id": {"type": "string"},
                        "key": {"type": "string"},
                        "project": {"type": "string"},
                        "number": {"type": "integer"},
                        "title": {"type": "string"},
                        "body": {"type": "string"},
                        "status": {"type": "string"},
                        "priority": {"type": ["string", "null"]},
                        "labels": {"type": "array", "items": {"type": "string"}}
                    }
                },
                "CreateIssueInput": {
                    "type": "object",
                    "required": ["title"],
                    "properties": {
                        "project": {"type": ["string", "null"]},
                        "title": {"type": "string"},
                        "body": {"type": "string", "default": ""},
                        "priority": {"type": ["string", "null"]},
                        "labels": {"type": "array", "items": {"type": "string"}, "default": []},
                        "assignee": {"type": ["string", "null"]},
                        "metadata": {"type": "object"},
                        "external": {"type": "object"}
                    }
                },
                "UpdateIssueInput": {
                    "type": "object",
                    "properties": {
                        "title": {"type": "string"},
                        "body": {"type": "string"},
                        "priority": {"oneOf": [{"type": "string"}, {"type": "null"}]},
                        "assignee": {"oneOf": [{"type": "string"}, {"type": "null"}]},
                        "metadata": {"type": "object"}
                    }
                },
                "CommentInput": {
                    "type": "object",
                    "required": ["body"],
                    "properties": {
                        "body": {"type": "string"},
                        "metadata": {"type": "object"},
                        "external": {"type": "object"}
                    }
                },
                "CreateTokenInput": {
                    "type": "object",
                    "required": ["actor", "name", "scopes"],
                    "properties": {
                        "actor": {"type": "string"},
                        "name": {"type": "string"},
                        "scopes": {"type": "array", "items": {"type": "string"}},
                        "projects": {"type": "array", "items": {"type": "string"}},
                        "expires_in": {"type": ["string", "null"]}
                    }
                },
                "PaginationQuery": {
                    "type": "object",
                    "properties": {
                        "limit": {"type": "integer", "minimum": 1, "maximum": 100, "default": 50},
                        "cursor": {"type": "string", "description": "Opaque cursor returned by the API"},
                        "sort": {"type": "string", "enum": ["created_desc", "created_asc", "updated_desc", "updated_asc", "priority_asc", "priority_desc", "key_asc", "key_desc"]}
                    }
                },
                "Page": {
                    "type": "object",
                    "properties": {
                        "items": {"type": "array"},
                        "next_cursor": {"type": ["string", "null"]}
                    }
                }
            }
        },
        "security": [{"bearerAuth": []}]
    })
}

fn openapi_op<T: AsRef<str>>(scopes: &[T]) -> Value {
    json!({
        "responses": {
            "200": {"description": "OK"},
            "400": {"description": "Bad Request", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorResponse"}}}},
            "401": {"description": "Unauthorized", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorResponse"}}}},
            "403": {"description": "Forbidden", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorResponse"}}}},
            "422": {"description": "Validation Error", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorResponse"}}}}
        },
        "x-issue-tracker-required-scopes": scopes.iter().map(AsRef::as_ref).collect::<Vec<_>>()
    })
}
