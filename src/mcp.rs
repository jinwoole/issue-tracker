use super::*;

const MCP_PROTOCOL_VERSION: &str = "2025-11-25";

pub(crate) async fn handle_mcp_request(
    state: &AppState,
    ctx: &AuthContext,
    request: Value,
) -> Value {
    let id = request.get("id").cloned().unwrap_or(json!(null));
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => json!({"jsonrpc": "2.0", "id": id, "result": {
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {"tools": {}, "resources": {}, "prompts": {}},
            "serverInfo": {"name": "issue-tracker", "version": "0.1.0"}
        }}),
        "notifications/initialized" => json!({"jsonrpc": "2.0", "id": id, "result": {}}),
        "tools/list" => {
            json!({"jsonrpc": "2.0", "id": id, "result": {"tools": mcp_tools(state, ctx).await}})
        }
        "resources/list" => {
            json!({"jsonrpc": "2.0", "id": id, "result": {"resources": mcp_resources(ctx)}})
        }
        "prompts/list" => {
            json!({"jsonrpc": "2.0", "id": id, "result": {"prompts": mcp_prompts()}})
        }
        "prompts/get" => match mcp_prompt_get(params) {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(err) => mcp_error(id, -32602, err),
        },
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let mut call_ctx = ctx.clone();
            call_ctx.request_id = new_id();
            match mcp_tool_call(state, &call_ctx, name, arguments).await {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err(err) => {
                    let code = if err.to_string().starts_with("unknown tool:") {
                        -32601
                    } else {
                        -32000
                    };
                    mcp_error(id, code, err)
                }
            }
        }
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            match mcp_resource_read(state, ctx, uri).await {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err(err) => mcp_error(id, -32000, err),
            }
        }
        _ => mcp_error(id, -32601, anyhow!("unknown method: {method}")),
    }
}

fn mcp_error(id: Value, code: i64, err: anyhow::Error) -> Value {
    let internal_message = err.to_string();
    let (message, error_code) =
        if let Some(required) = internal_message.strip_prefix("__forbidden__:") {
            (
                "forbidden",
                json!({"code": "forbidden", "required": required}),
            )
        } else if let Some((entity, key)) = internal_message.split_once(" not found: ") {
            (
                "not found",
                json!({"code": "not_found", "entity": entity, "key": key}),
            )
        } else if internal_message.starts_with("unknown method:")
            || internal_message.starts_with("unknown tool:")
        {
            ("not found", json!({"code": "not_found"}))
        } else if code == -32602 {
            ("invalid request", json!({"code": "validation"}))
        } else {
            tracing::warn!(error = %internal_message, "MCP request failed");
            ("request failed", json!({"code": "validation"}))
        };
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message, "data": error_code}})
}

#[derive(Clone, Copy)]
struct McpToolSpec {
    name: &'static str,
    description: &'static str,
    scope: &'static str,
    action: Action,
    schema: fn() -> Value,
}

fn mcp_tool_specs() -> Vec<McpToolSpec> {
    vec![
        McpToolSpec {
            name: "issue.search",
            description: "Search issues",
            scope: "issue:read",
            action: Action::IssueRead,
            schema: mcp_schema_issue_search,
        },
        McpToolSpec {
            name: "issue.get",
            description: "Get an issue",
            scope: "issue:read",
            action: Action::IssueRead,
            schema: mcp_schema_issue_get,
        },
        McpToolSpec {
            name: "issue.create",
            description: "Create an issue",
            scope: "issue:create",
            action: Action::IssueCreate,
            schema: mcp_schema_issue_create,
        },
        McpToolSpec {
            name: "issue.update",
            description: "Update an issue",
            scope: "issue:update",
            action: Action::IssueUpdate,
            schema: mcp_schema_issue_update,
        },
        McpToolSpec {
            name: "issue.change_status",
            description: "Change issue status",
            scope: "issue:status",
            action: Action::IssueStatus,
            schema: mcp_schema_issue_status,
        },
        McpToolSpec {
            name: "issue.comment",
            description: "Add a comment",
            scope: "issue:comment",
            action: Action::IssueComment,
            schema: mcp_schema_issue_comment,
        },
        McpToolSpec {
            name: "issue.set_external",
            description: "Set external correlation",
            scope: "external:write",
            action: Action::ExternalWrite,
            schema: mcp_schema_issue_external,
        },
    ]
}

async fn mcp_tools(state: &AppState, ctx: &AuthContext) -> Value {
    let mut tools = Vec::new();
    for spec in mcp_tool_specs() {
        if mcp_action_allowed(state, ctx, spec.action).await {
            tools.push(json!({
                "name": spec.name,
                "description": spec.description,
                "inputSchema": (spec.schema)(),
                "annotations": {"requiredScope": spec.scope}
            }));
        }
    }
    Value::Array(tools)
}

async fn mcp_action_allowed(state: &AppState, ctx: &AuthContext, action: Action) -> bool {
    if authorize(&state.pool, ctx, action, None, None)
        .await
        .is_ok()
    {
        return true;
    }
    if matches!(
        action,
        Action::ConfigWrite | Action::ActorManage | Action::ProjectManage
    ) {
        return false;
    }
    let mut qb =
        QueryBuilder::new("SELECT project_id, key FROM projects WHERE status != 'archived'");
    if !ctx.project_allowlist.is_empty() {
        qb.push(" AND key IN (");
        let mut separated = qb.separated(", ");
        for project in &ctx.project_allowlist {
            separated.push_bind(project);
        }
        separated.push_unseparated(")");
    }
    let Ok(rows) = qb.build().fetch_all(&state.pool).await else {
        return false;
    };
    for row in rows {
        let Ok(project_id) = row.try_get::<String, _>("project_id") else {
            continue;
        };
        let Ok(project_key) = row.try_get::<String, _>("key") else {
            continue;
        };
        if authorize(
            &state.pool,
            ctx,
            action,
            Some(&project_id),
            Some(&project_key),
        )
        .await
        .is_ok()
        {
            return true;
        }
    }
    false
}

fn mcp_resources(ctx: &AuthContext) -> Value {
    let mut resources = Vec::new();
    if ensure_scope(ctx, "project:read").is_ok() {
        resources.push(json!({"uri": "issue-tracker://workspace", "name": "workspace", "mimeType": "application/json"}));
        resources.push(json!({"uri": "issue-tracker://project/{key}", "name": "project", "mimeType": "application/json"}));
    }
    if ensure_scope(ctx, "issue:read").is_ok() {
        resources.push(json!({"uri": "issue-tracker://query/issues", "name": "issues query", "mimeType": "application/json"}));
        resources.push(json!({"uri": "issue-tracker://issue/{key}", "name": "issue", "mimeType": "application/json"}));
        resources.push(json!({"uri": "issue-tracker://issue/{key}/comments", "name": "issue comments", "mimeType": "application/json"}));
    }
    if ensure_scope(ctx, "event:read").is_ok() {
        resources.push(json!({"uri": "issue-tracker://issue/{key}/events", "name": "issue events", "mimeType": "application/json"}));
    }
    if ensure_scope(ctx, "actor:read").is_ok() {
        resources.push(json!({"uri": "issue-tracker://actor/{handle}", "name": "actor", "mimeType": "application/json"}));
    }
    if ensure_scope(ctx, "config:read").is_ok() {
        resources.push(json!({"uri": "issue-tracker://config", "name": "config", "mimeType": "application/json"}));
    }
    Value::Array(resources)
}

fn mcp_prompts() -> Value {
    json!([
        {"name": "triage_issue", "arguments": [{"name": "issue_key", "required": true}]},
        {"name": "summarize_project", "arguments": [{"name": "project", "required": true}, {"name": "status", "required": false}]},
        {"name": "write_status_update", "arguments": [{"name": "project", "required": true}, {"name": "from", "required": false}, {"name": "to", "required": false}]}
    ])
}

fn mcp_prompt_get(params: Value) -> Result<Value> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("prompt name is required"))?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let text = match name {
        "triage_issue" => {
            let issue_key = arguments
                .get("issue_key")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("issue_key is required"))?;
            format!("Review issue {issue_key}. Summarize the problem, assess priority, identify useful labels, and propose the next action.")
        }
        "summarize_project" => {
            let project = arguments
                .get("project")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("project is required"))?;
            let status = arguments
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("any");
            format!("Summarize project {project} issues with status {status}. Highlight blockers, recent movement, and recommended follow-up.")
        }
        "write_status_update" => {
            let from = arguments
                .get("from")
                .and_then(Value::as_str)
                .unwrap_or("the previous update");
            let to = arguments.get("to").and_then(Value::as_str).unwrap_or("now");
            format!("Write a concise issue-tracker status update covering changes from {from} to {to}, including completed work, current risks, and next steps.")
        }
        _ => return Err(anyhow!("unknown prompt: {name}")),
    };
    Ok(json!({
        "description": name,
        "messages": [{
            "role": "user",
            "content": {"type": "text", "text": text}
        }]
    }))
}

fn mcp_schema_issue_search() -> Value {
    json!({
        "type": "object",
        "properties": {
            "project": {"type": "string"},
            "q": {"type": "string"},
            "status": {"type": "array", "items": {"type": "string"}},
            "labels": {"type": "array", "items": {"type": "string"}},
            "assignee": {"type": "string"},
            "limit": {"type": "integer", "minimum": 1, "maximum": 100}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_get() -> Value {
    json!({
        "type": "object",
        "required": ["key"],
        "properties": {
            "key": {"type": "string"},
            "include_comments": {"type": "boolean"},
            "include_events": {"type": "boolean"}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_create() -> Value {
    json!({
        "type": "object",
        "required": ["title"],
        "properties": {
            "project": {"type": "string"},
            "title": {"type": "string"},
            "body": {"type": "string"},
            "priority": {"type": "string"},
            "labels": {"type": "array", "items": {"type": "string"}},
            "assignee": {"type": "string"},
            "metadata": {"type": "object"},
            "external": {"type": "object"}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_update() -> Value {
    json!({
        "type": "object",
        "required": ["key"],
        "properties": {
            "key": {"type": "string"},
            "title": {"type": "string"},
            "body": {"type": "string"},
            "priority": {"type": ["string", "null"]},
            "assignee": {"type": ["string", "null"]},
            "metadata": {"type": "object"}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_status() -> Value {
    json!({
        "type": "object",
        "required": ["key", "status"],
        "properties": {
            "key": {"type": "string"},
            "status": {"type": "string"},
            "reason": {"type": "string"}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_comment() -> Value {
    json!({
        "type": "object",
        "required": ["key", "body"],
        "properties": {
            "key": {"type": "string"},
            "body": {"type": "string"},
            "metadata": {"type": "object"},
            "external": {"type": "object"}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_external() -> Value {
    json!({
        "type": "object",
        "required": ["key"],
        "properties": {
            "key": {"type": "string"},
            "run_id": {"type": "string"},
            "trace_id": {"type": "string"},
            "pr_number": {"type": "integer"},
            "pr_url": {"type": "string"},
            "url": {"type": "string"}
        },
        "additionalProperties": true
    })
}

fn mcp_issue_query_from_uri(uri: &str) -> Result<ListQuery> {
    let mut query = ListQuery::default_for_resource();
    if let Some((_, raw_query)) = uri.split_once('?') {
        for (key, value) in form_urlencoded::parse(raw_query.as_bytes()) {
            match key.as_ref() {
                "project" => query.project = Some(value.into_owned()),
                "status" => query.status = Some(value.into_owned()),
                "q" => query.q = Some(value.into_owned()),
                "label" => query.label = Some(value.into_owned()),
                "assignee" => query.assignee = Some(value.into_owned()),
                "reporter" => query.reporter = Some(value.into_owned()),
                "priority" => query.priority = Some(value.into_owned()),
                "limit" => {
                    query.limit = Some(
                        value
                            .parse::<i64>()
                            .map_err(|_| anyhow!("invalid limit in resource uri"))?,
                    );
                }
                "cursor" => query.cursor = Some(value.into_owned()),
                "sort" => query.sort = Some(value.into_owned()),
                "archived" => {
                    query.archived = Some(match value.as_ref() {
                        "true" => true,
                        "false" => false,
                        _ => return Err(anyhow!("invalid archived in resource uri")),
                    });
                }
                _ => return Err(anyhow!("unsupported issue query parameter: {key}")),
            }
        }
    }
    Ok(query)
}

async fn mcp_tool_call(
    state: &AppState,
    ctx: &AuthContext,
    name: &str,
    args: Value,
) -> Result<Value> {
    match name {
        "issue.search" => {
            ensure_scope(ctx, "issue:read").map_err(anyhow_from_tracker)?;
            let query = ListQuery {
                limit: args.get("limit").and_then(Value::as_i64),
                cursor: None,
                q: args.get("q").and_then(Value::as_str).map(str::to_string),
                project: args
                    .get("project")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                status: None,
                statuses: strings_from_array(args.get("status"))?,
                label: None,
                labels: strings_from_array(args.get("labels"))?,
                assignee: args
                    .get("assignee")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                reporter: None,
                priority: None,
                archived: Some(false),
                sort: None,
            };
            let page = list_issues(state, ctx, &query).await?;
            Ok(mcp_tool_result(&page)?)
        }
        "issue.get" => {
            ensure_scope(ctx, "issue:read").map_err(anyhow_from_tracker)?;
            let key = args
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("key is required"))?;
            let issue = get_issue_view(&state.pool, key, ctx).await?;
            let mut output = serde_json::to_value(issue)?;
            if args
                .get("include_comments")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                output["comments"] = serde_json::to_value(
                    list_comments(state, ctx, key, &ListQuery::default_for_resource()).await?,
                )?;
            }
            if args
                .get("include_events")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                ensure_scope(ctx, "event:read").map_err(anyhow_from_tracker)?;
                let issue = issue_lookup(&state.pool, key).await?;
                authorize(
                    &state.pool,
                    ctx,
                    Action::EventRead,
                    Some(&issue.project_id),
                    Some(&issue.project_key),
                )
                .await
                .map_err(anyhow_from_tracker)?;
                output["events"] = serde_json::to_value(
                    list_events(
                        &state.pool,
                        ctx,
                        Some(&issue.issue_id),
                        &ListQuery::default_for_resource(),
                    )
                    .await?,
                )?;
            }
            Ok(mcp_tool_result(&output)?)
        }
        "issue.create" => {
            ensure_scope(ctx, "issue:create").map_err(anyhow_from_tracker)?;
            let input: CreateIssueInput = serde_json::from_value(args)?;
            Ok(mcp_tool_result(&create_issue(state, ctx, input).await?)?)
        }
        "issue.update" => {
            ensure_scope(ctx, "issue:update").map_err(anyhow_from_tracker)?;
            let key = args
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("key is required"))?
                .to_string();
            let input: UpdateIssueInput = serde_json::from_value(args)?;
            Ok(mcp_tool_result(
                &update_issue(state, ctx, &key, input).await?,
            )?)
        }
        "issue.change_status" => {
            ensure_scope(ctx, "issue:status").map_err(anyhow_from_tracker)?;
            let key = args
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("key is required"))?
                .to_string();
            let input: StatusInput = serde_json::from_value(args)?;
            Ok(mcp_tool_result(
                &change_status(state, ctx, &key, input).await?,
            )?)
        }
        "issue.comment" => {
            ensure_scope(ctx, "issue:comment").map_err(anyhow_from_tracker)?;
            let key = args
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("key is required"))?
                .to_string();
            let input: CommentInput = serde_json::from_value(args)?;
            Ok(mcp_tool_result(
                &add_comment(state, ctx, &key, input).await?,
            )?)
        }
        "issue.set_external" => {
            ensure_scope(ctx, "external:write").map_err(anyhow_from_tracker)?;
            let key = args
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("key is required"))?
                .to_string();
            let mut external = args;
            if let Some(obj) = external.as_object_mut() {
                obj.remove("key");
            }
            Ok(mcp_tool_result(
                &set_external_refs(state, ctx, &key, external).await?,
            )?)
        }
        _ => Err(anyhow!("unknown tool: {name}")),
    }
}

fn strings_from_array(value: Option<&Value>) -> Result<Vec<String>> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(items) = value.as_array() else {
        return Err(anyhow!("array value is required"));
    };
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| anyhow!("array items must be strings"))
        })
        .collect()
}

fn mcp_tool_result<T: Serialize>(value: &T) -> Result<Value> {
    let structured = serde_json::to_value(value)?;
    Ok(json!({
        "content": [{"type": "text", "text": serde_json::to_string(&structured)?}],
        "structuredContent": structured
    }))
}

async fn mcp_resource_read(state: &AppState, ctx: &AuthContext, uri: &str) -> Result<Value> {
    if uri == "issue-tracker://workspace" {
        ensure_scope(ctx, "project:read").map_err(anyhow_from_tracker)?;
        let row = sqlx::query("SELECT name FROM workspaces LIMIT 1")
            .fetch_one(&state.pool)
            .await?;
        return Ok(
            json!({"contents": [{"uri": uri, "mimeType": "application/json", "text": serde_json::to_string(&json!({"name": row.try_get::<String, _>("name")?}))?}]}),
        );
    }
    if uri == "issue-tracker://config" {
        ensure_scope(ctx, "config:read").map_err(anyhow_from_tracker)?;
        return Ok(
            json!({"contents": [{"uri": uri, "mimeType": "application/json", "text": serde_json::to_string(&*state.config)?}]}),
        );
    }
    if let Some(key) = uri.strip_prefix("issue-tracker://issue/") {
        ensure_scope(ctx, "issue:read").map_err(anyhow_from_tracker)?;
        if let Some(key) = key.strip_suffix("/comments") {
            let query = ListQuery::default_for_resource();
            return Ok(
                json!({"contents": [{"uri": uri, "mimeType": "application/json", "text": serde_json::to_string(&list_comments(state, ctx, key, &query).await?)?}]}),
            );
        }
        if let Some(key) = key.strip_suffix("/events") {
            ensure_scope(ctx, "event:read").map_err(anyhow_from_tracker)?;
            let issue = issue_lookup(&state.pool, key).await?;
            ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
            authorize(
                &state.pool,
                ctx,
                Action::EventRead,
                Some(&issue.project_id),
                Some(&issue.project_key),
            )
            .await
            .map_err(anyhow_from_tracker)?;
            let query = ListQuery::default_for_resource();
            return Ok(
                json!({"contents": [{"uri": uri, "mimeType": "application/json", "text": serde_json::to_string(&list_events(&state.pool, ctx, Some(&issue.issue_id), &query).await?)?}]}),
            );
        }
        let key = key.split('/').next().unwrap_or(key);
        return Ok(
            json!({"contents": [{"uri": uri, "mimeType": "application/json", "text": serde_json::to_string(&get_issue_view(&state.pool, key, ctx).await?)?}]}),
        );
    }
    if let Some(key) = uri.strip_prefix("issue-tracker://project/") {
        ensure_scope(ctx, "project:read").map_err(anyhow_from_tracker)?;
        ensure_project_allowed(ctx, key).map_err(anyhow_from_tracker)?;
        return Ok(
            json!({"contents": [{"uri": uri, "mimeType": "application/json", "text": serde_json::to_string(&get_project_view(&state.pool, key).await?)?}]}),
        );
    }
    if let Some(handle) = uri.strip_prefix("issue-tracker://actor/") {
        ensure_scope(ctx, "actor:read").map_err(anyhow_from_tracker)?;
        return Ok(
            json!({"contents": [{"uri": uri, "mimeType": "application/json", "text": serde_json::to_string(&get_actor_view(&state.pool, handle).await?)?}]}),
        );
    }
    if uri.starts_with("issue-tracker://query/issues") {
        let query = mcp_issue_query_from_uri(uri)?;
        return Ok(
            json!({"contents": [{"uri": uri, "mimeType": "application/json", "text": serde_json::to_string(&list_issues(state, ctx, &query).await?)?}]}),
        );
    }
    Ok(json!({"contents": []}))
}
