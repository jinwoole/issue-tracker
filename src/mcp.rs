use super::*;
use rmcp::{
    model::{
        AnnotateAble, CallToolRequestParams, CallToolResult, ErrorCode, GetPromptRequestParams,
        GetPromptResult, ListPromptsResult, ListResourceTemplatesResult, ListResourcesResult,
        ListToolsResult, Meta, PaginatedRequestParams, Prompt, PromptArgument, PromptMessage,
        PromptMessageRole, RawResource, RawResourceTemplate, ReadResourceRequestParams,
        ReadResourceResult, Resource, ResourceContents, ResourceTemplate, ServerCapabilities,
        ServerInfo, Tool, ToolAnnotations,
    },
    service::{RequestContext, RoleServer},
    transport::streamable_http_server::{
        session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
    },
    ErrorData as McpError, ServerHandler,
};

pub(crate) struct IssueTrackerMcp {
    state: Arc<AppState>,
}

impl IssueTrackerMcp {
    fn new(state: Arc<AppState>) -> Self {
        Self { state }
    }

    async fn auth_context(
        &self,
        context: &RequestContext<RoleServer>,
    ) -> std::result::Result<AuthContext, McpError> {
        let parts = context
            .extensions
            .get::<axum::http::request::Parts>()
            .ok_or_else(|| {
                McpError::invalid_request(
                    "missing HTTP request context",
                    Some(json!({"code": "request_context"})),
                )
            })?;
        require_auth_any(&self.state, &parts.headers)
            .await
            .map_err(tracker_error_to_mcp)
    }
}

pub(crate) fn mcp_service(
    state: Arc<AppState>,
) -> StreamableHttpService<IssueTrackerMcp, LocalSessionManager> {
    StreamableHttpService::new(
        move || Ok(IssueTrackerMcp::new(state.clone())),
        Default::default(),
        StreamableHttpServerConfig::default()
            .with_stateful_mode(false)
            .with_json_response(true)
            .with_sse_keep_alive(None)
            .with_allowed_origins(["http://localhost", "http://127.0.0.1", "http://[::1]"]),
    )
}

impl ServerHandler for IssueTrackerMcp {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .enable_prompts()
                .build(),
        )
        .with_server_info(rmcp::model::Implementation::new(
            "issue-tracker",
            env!("CARGO_PKG_VERSION"),
        ))
        .with_instructions("Issue tracker tools for searching, reading, and updating local issues.")
    }

    async fn initialize(
        &self,
        request: rmcp::model::InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<rmcp::model::InitializeResult, McpError> {
        let _ctx = self.auth_context(&context).await?;
        if context.peer.peer_info().is_none() {
            context.peer.set_peer_info(request);
        }
        Ok(self.get_info())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListToolsResult, McpError> {
        let ctx = self.auth_context(&context).await?;
        Ok(ListToolsResult::with_all_items(
            mcp_tools(&self.state, &ctx).await,
        ))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResult, McpError> {
        let mut ctx = self.auth_context(&context).await?;
        ctx.request_id = new_id();
        let args = Value::Object(request.arguments.unwrap_or_default());
        mcp_tool_call(&self.state, &ctx, request.name.as_ref(), args)
            .await
            .map_err(anyhow_to_mcp_error)
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListResourcesResult, McpError> {
        let ctx = self.auth_context(&context).await?;
        Ok(ListResourcesResult::with_all_items(mcp_resources(&ctx)))
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListResourceTemplatesResult, McpError> {
        let ctx = self.auth_context(&context).await?;
        Ok(ListResourceTemplatesResult::with_all_items(
            mcp_resource_templates(&ctx),
        ))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<ReadResourceResult, McpError> {
        let ctx = self.auth_context(&context).await?;
        mcp_resource_read(&self.state, &ctx, &request.uri)
            .await
            .map_err(anyhow_to_mcp_error)
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListPromptsResult, McpError> {
        let _ctx = self.auth_context(&context).await?;
        Ok(ListPromptsResult::with_all_items(mcp_prompts()))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<GetPromptResult, McpError> {
        let _ctx = self.auth_context(&context).await?;
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let text = mcp_prompt_text(&request.name, arguments).map_err(anyhow_to_mcp_error)?;
        Ok(GetPromptResult::new(vec![PromptMessage::new_text(
            PromptMessageRole::User,
            text,
        )]))
    }
}

fn tracker_error_to_mcp(err: IssueTrackerError) -> McpError {
    match err {
        IssueTrackerError::Unauthorized => McpError::new(
            ErrorCode::INVALID_REQUEST,
            "unauthorized",
            Some(json!({"code": "unauthorized"})),
        ),
        IssueTrackerError::Forbidden { required } => McpError::new(
            ErrorCode::INTERNAL_ERROR,
            "forbidden",
            Some(json!({"code": "forbidden", "required": required})),
        ),
        IssueTrackerError::ActorInactive { handle, status } => McpError::new(
            ErrorCode::INTERNAL_ERROR,
            "forbidden",
            Some(json!({
                "code": "forbidden",
                "required": "active actor",
                "reason": "actor_inactive",
                "actor": {
                    "handle": handle,
                    "status": status
                }
            })),
        ),
        IssueTrackerError::NotFound { entity, key } => McpError::new(
            ErrorCode::RESOURCE_NOT_FOUND,
            "not found",
            Some(json!({"code": "not_found", "entity": entity, "key": key})),
        ),
        IssueTrackerError::Validation { field, message } => McpError::invalid_params(
            "invalid request",
            Some(json!({"code": "validation", "field": field, "message": message})),
        ),
        other => McpError::internal_error(
            "request failed",
            Some(json!({"code": "validation", "message": other.to_string()})),
        ),
    }
}

fn anyhow_to_mcp_error(err: anyhow::Error) -> McpError {
    if let Some(err) = err.downcast_ref::<IssueTrackerError>() {
        return tracker_error_to_mcp(err.clone());
    }
    let message = err.to_string();
    if let Some(required) = message.strip_prefix("__forbidden__:") {
        return McpError::new(
            ErrorCode::INTERNAL_ERROR,
            "forbidden",
            Some(json!({"code": "forbidden", "required": required})),
        );
    }
    if let Some((entity, key)) = message.split_once(" not found: ") {
        return McpError::new(
            ErrorCode::RESOURCE_NOT_FOUND,
            "not found",
            Some(json!({"code": "not_found", "entity": entity, "key": key})),
        );
    }
    if message.starts_with("unknown tool:") {
        return McpError::new(
            ErrorCode::METHOD_NOT_FOUND,
            "not found",
            Some(json!({"code": "not_found"})),
        );
    }
    McpError::invalid_params(
        "invalid request",
        Some(json!({"code": "validation", "message": message})),
    )
}

#[derive(Clone, Copy)]
struct McpToolSpec {
    name: &'static str,
    description: &'static str,
    scope: &'static str,
    action: Action,
    schema: fn(&AppState) -> Value,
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
        McpToolSpec {
            name: "alignment.get",
            description: "Get an issue's Agent Alignment Review",
            scope: "alignment:read",
            action: Action::AlignmentRead,
            schema: mcp_schema_alignment_get,
        },
        McpToolSpec {
            name: "alignment.submit",
            description: "Submit or update an Agent Alignment Review",
            scope: "alignment:write",
            action: Action::AlignmentWrite,
            schema: mcp_schema_alignment_submit,
        },
        McpToolSpec {
            name: "alignment.decide",
            description: "Record an independent decision on an Agent Alignment Review",
            scope: "alignment:write",
            action: Action::AlignmentWrite,
            schema: mcp_schema_alignment_decide,
        },
    ]
}

async fn mcp_tools(state: &AppState, ctx: &AuthContext) -> Vec<Tool> {
    let mut tools = vec![mcp_me_tool()];
    for spec in mcp_tool_specs() {
        if mcp_action_allowed(state, ctx, spec.action).await {
            tools.push(mcp_tool(state, spec));
        }
    }
    tools
}

fn mcp_me_tool() -> Tool {
    let mut meta = Meta::new();
    meta.0.insert(
        "requiredScope".to_string(),
        Value::String("authenticated".to_string()),
    );
    Tool::new(
        "actor.me",
        "Get current authenticated actor and token",
        schema_object(mcp_schema_empty()),
    )
    .with_annotations(
        ToolAnnotations::new()
            .read_only(true)
            .destructive(false)
            .open_world(false),
    )
    .with_meta(meta)
}

fn mcp_tool(state: &AppState, spec: McpToolSpec) -> Tool {
    let mut meta = Meta::new();
    meta.0.insert(
        "requiredScope".to_string(),
        Value::String(spec.scope.to_string()),
    );
    Tool::new(
        spec.name,
        spec.description,
        schema_object((spec.schema)(state)),
    )
    .with_annotations(tool_annotations(spec.action))
    .with_meta(meta)
}

fn tool_annotations(action: Action) -> ToolAnnotations {
    let read_only = matches!(action, Action::IssueRead | Action::AlignmentRead);
    ToolAnnotations::new()
        .read_only(read_only)
        .destructive(!read_only)
        .open_world(false)
}

fn schema_object(schema: Value) -> Map<String, Value> {
    match schema {
        Value::Object(obj) => obj,
        _ => Map::new(),
    }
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

fn mcp_resources(ctx: &AuthContext) -> Vec<Resource> {
    let mut resources = vec![mcp_resource("issue-tracker://me", "current identity")];
    if ensure_scope(ctx, "project:read").is_ok() {
        resources.push(mcp_resource("issue-tracker://workspace", "workspace"));
    }
    if ensure_scope(ctx, "issue:read").is_ok() {
        resources.push(mcp_resource("issue-tracker://query/issues", "issues query"));
    }
    if ensure_scope(ctx, "config:read").is_ok() {
        resources.push(mcp_resource("issue-tracker://config", "config"));
    }
    resources
}

fn mcp_resource_templates(ctx: &AuthContext) -> Vec<ResourceTemplate> {
    let mut templates = Vec::new();
    if ensure_scope(ctx, "project:read").is_ok() {
        templates.push(mcp_resource_template(
            "issue-tracker://project/{key}",
            "project",
        ));
    }
    if ensure_scope(ctx, "issue:read").is_ok() {
        templates.push(mcp_resource_template(
            "issue-tracker://issue/{key}",
            "issue",
        ));
        templates.push(mcp_resource_template(
            "issue-tracker://issue/{key}/comments",
            "issue comments",
        ));
    }
    if ensure_scope(ctx, "issue:read").is_ok() && ensure_scope(ctx, "event:read").is_ok() {
        templates.push(mcp_resource_template(
            "issue-tracker://issue/{key}/events",
            "issue events",
        ));
    }
    if ensure_scope(ctx, "actor:read").is_ok() {
        templates.push(mcp_resource_template(
            "issue-tracker://actor/{handle}",
            "actor",
        ));
    }
    templates
}

fn mcp_resource(uri: &str, name: &str) -> Resource {
    RawResource::new(uri, name)
        .with_mime_type("application/json")
        .no_annotation()
}

fn mcp_resource_template(uri_template: &str, name: &str) -> ResourceTemplate {
    RawResourceTemplate::new(uri_template, name)
        .with_mime_type("application/json")
        .no_annotation()
}

fn mcp_prompts() -> Vec<Prompt> {
    vec![
        Prompt::new(
            "triage_issue",
            Some("Review and triage an issue"),
            Some(vec![PromptArgument::new("issue_key").with_required(true)]),
        ),
        Prompt::new(
            "summarize_project",
            Some("Summarize project issues"),
            Some(vec![
                PromptArgument::new("project").with_required(true),
                PromptArgument::new("status").with_required(false),
            ]),
        ),
        Prompt::new(
            "write_status_update",
            Some("Write a project status update"),
            Some(vec![
                PromptArgument::new("project").with_required(true),
                PromptArgument::new("from").with_required(false),
                PromptArgument::new("to").with_required(false),
            ]),
        ),
    ]
}

fn mcp_prompt_text(name: &str, arguments: Value) -> Result<String> {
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
    Ok(text)
}

fn mcp_schema_empty() -> Value {
    json!({
        "type": "object",
        "properties": {},
        "additionalProperties": false
    })
}

fn project_schema(state: &AppState, description: impl Into<String>) -> Value {
    let mut schema = json!({
        "type": "string",
        "description": description.into(),
        "default": state.config.defaults.project,
    });
    schema["examples"] = json!([state.config.defaults.project]);
    schema
}

fn status_schema(state: &AppState, description: impl Into<String>) -> Value {
    string_enum_schema(
        state.config.statuses.keys().cloned().collect(),
        description.into(),
    )
}

fn priority_schema(state: &AppState, nullable: bool, description: impl Into<String>) -> Value {
    let details = state
        .config
        .priorities
        .iter()
        .map(|(key, priority)| format!("{key} = {}", priority.label))
        .collect::<Vec<_>>()
        .join(", ");
    let description = if details.is_empty() {
        description.into()
    } else {
        format!("{} Available values: {details}.", description.into())
    };
    if nullable {
        nullable_string_enum_schema(
            state.config.priorities.keys().cloned().collect(),
            description,
        )
    } else {
        string_enum_schema(
            state.config.priorities.keys().cloned().collect(),
            description,
        )
    }
}

fn label_schema(state: &AppState) -> Value {
    let examples = state
        .config
        .labels
        .iter()
        .map(|(key, label)| label.name.clone().unwrap_or_else(|| key.clone()))
        .collect::<Vec<_>>();
    let mut schema = json!({
        "type": "string",
        "description": "Label name. Must be lowercase kebab-case.",
        "pattern": "^[a-z0-9-]+$",
        "maxLength": 64
    });
    if !examples.is_empty() {
        schema["examples"] = json!(examples);
    }
    schema
}

fn sort_schema() -> Value {
    string_enum_schema(
        [
            "created_desc",
            "created_asc",
            "updated_desc",
            "updated_asc",
            "priority_asc",
            "priority_desc",
            "key_asc",
            "key_desc",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
        "Issue sort order. Defaults to updated_desc.",
    )
}

fn string_enum_schema(values: Vec<String>, description: impl Into<String>) -> Value {
    let mut schema = json!({
        "type": "string",
        "description": description.into(),
    });
    if !values.is_empty() {
        schema["enum"] = json!(values);
    }
    schema
}

fn nullable_string_enum_schema(values: Vec<String>, description: String) -> Value {
    let mut enum_values = values.into_iter().map(Value::String).collect::<Vec<_>>();
    enum_values.push(Value::Null);
    json!({
        "type": ["string", "null"],
        "enum": enum_values,
        "description": description,
    })
}

fn mcp_schema_issue_search(state: &AppState) -> Value {
    json!({
        "type": "object",
        "properties": {
            "project": project_schema(state, "Project key to search within. Omit to search every allowed project."),
            "q": {"type": "string", "description": "Full-text search query for issue title and body."},
            "status": {
                "type": "array",
                "description": "Statuses to include. Use configured status keys, not display labels.",
                "items": status_schema(state, "Configured status key.")
            },
            "labels": {
                "type": "array",
                "description": "Issue labels to require. Labels must be lowercase kebab-case, for example needs-triage.",
                "items": label_schema(state)
            },
            "assignee": {"type": "string", "description": "Assignee user handle."},
            "priority": priority_schema(state, false, "Priority key to filter by. Use configured keys, not labels such as Low."),
            "archived": {"type": "boolean", "description": "When true, include archived issues. Defaults to false."},
            "sort": sort_schema(),
            "limit": {"type": "integer", "minimum": 1, "maximum": 100, "description": "Maximum number of issues to return."}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_get(_state: &AppState) -> Value {
    json!({
        "type": "object",
        "required": ["key"],
        "properties": {
            "key": {"type": "string", "description": "Issue key, for example CORE-1."},
            "include_comments": {"type": "boolean", "description": "Include issue comments in the response."},
            "include_events": {"type": "boolean", "description": "Include issue event history in the response."}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_create(state: &AppState) -> Value {
    json!({
        "type": "object",
        "required": ["title"],
        "properties": {
            "project": project_schema(state, format!("Project key. Defaults to {} when omitted.", state.config.defaults.project)),
            "title": {"type": "string", "description": "Required issue title. Must not be blank."},
            "body": {"type": "string", "description": "Issue body in plain text or Markdown. Maximum size is 1 MiB."},
            "priority": priority_schema(state, true, "Optional priority key. Use configured keys, not labels such as Low. Omit or pass null for no priority."),
            "labels": {
                "type": "array",
                "description": "Labels to attach. Each label must be lowercase kebab-case, for example needs-triage.",
                "items": label_schema(state),
                "maxItems": 50
            },
            "assignee": {"type": ["string", "null"], "description": "Active user handle to assign, or null/omit for unassigned."},
            "metadata": {"type": "object", "description": "Arbitrary JSON metadata stored with the issue."},
            "external": {"type": "object", "description": "External correlation data such as run_id, trace_id, pr_number, pr_url, or url."}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_update(state: &AppState) -> Value {
    json!({
        "type": "object",
        "required": ["key"],
        "properties": {
            "key": {"type": "string", "description": "Issue key, for example CORE-1."},
            "title": {"type": "string", "description": "Replacement title. Omit to leave unchanged."},
            "body": {"type": "string", "description": "Replacement body. Omit to leave unchanged."},
            "priority": priority_schema(state, true, "Replacement priority key. Use configured keys, not labels such as Low. Pass null to clear priority."),
            "assignee": {"type": ["string", "null"], "description": "Replacement assignee user handle. Pass null to clear assignee."},
            "metadata": {"type": "object", "description": "Replacement metadata object. Omit to leave unchanged."}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_status(state: &AppState) -> Value {
    json!({
        "type": "object",
        "required": ["key", "status"],
        "properties": {
            "key": {"type": "string", "description": "Issue key, for example CORE-1."},
            "status": status_schema(state, "Target status key. Use configured status keys, not display labels."),
            "reason": {"type": "string", "description": "Optional reason to include in the status change event."}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_comment(_state: &AppState) -> Value {
    json!({
        "type": "object",
        "required": ["key", "body"],
        "properties": {
            "key": {"type": "string", "description": "Issue key, for example CORE-1."},
            "body": {"type": "string", "description": "Comment body. Must not be blank."},
            "metadata": {"type": "object", "description": "Arbitrary JSON metadata stored with the comment."},
            "external": {"type": "object", "description": "External correlation data for the comment."}
        },
        "additionalProperties": false
    })
}

fn mcp_schema_issue_external(_state: &AppState) -> Value {
    json!({
        "type": "object",
        "required": ["key"],
        "properties": {
            "key": {"type": "string", "description": "Issue key, for example CORE-1."},
            "run_id": {"type": "string", "description": "External run identifier."},
            "trace_id": {"type": "string", "description": "External trace identifier."},
            "pr_number": {"type": "integer", "description": "Related pull request number."},
            "pr_url": {"type": "string", "description": "Related pull request URL."},
            "url": {"type": "string", "description": "Related external URL."}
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

fn mcp_schema_alignment_get(_state: &AppState) -> Value {
    json!({
        "type": "object",
        "required": ["key"],
        "properties": {
            "key": {"type": "string", "description": "Issue key, for example CORE-1."}
        }
    })
}

fn mcp_schema_alignment_submit(_state: &AppState) -> Value {
    json!({
        "type": "object",
        "required": ["key", "summary"],
        "properties": {
            "key": {"type": "string", "description": "Issue key, for example CORE-1."},
            "summary": {"type": "string", "description": "Alignment review summary."},
            "evidence": {"type": "object", "description": "Evidence JSON, such as diffs, tests, logs, links."},
            "notes": {"type": "object", "description": "Policy/ADR/docs/code consistency notes."},
            "metadata": {"type": "object"}
        }
    })
}

fn mcp_schema_alignment_decide(_state: &AppState) -> Value {
    json!({
        "type": "object",
        "required": ["key", "decision"],
        "properties": {
            "key": {"type": "string", "description": "Issue key, for example CORE-1."},
            "decision": {"type": "string", "enum": ["approved", "changes_requested", "rejected", "needs_review"]},
            "rationale": {"type": "string"},
            "metadata": {"type": "object"}
        }
    })
}

async fn mcp_tool_call(
    state: &AppState,
    ctx: &AuthContext,
    name: &str,
    args: Value,
) -> Result<CallToolResult> {
    match name {
        "actor.me" => Ok(mcp_tool_result(&current_identity_view(state, ctx).await?)?),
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
                priority: args
                    .get("priority")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                archived: Some(false),
                sort: args.get("sort").and_then(Value::as_str).map(str::to_string),
            };
            let query = ListQuery {
                archived: args
                    .get("archived")
                    .and_then(Value::as_bool)
                    .or(query.archived),
                ..query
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
                let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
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
        "alignment.get" => {
            ensure_scope(ctx, "alignment:read").map_err(anyhow_from_tracker)?;
            let key = args
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("key is required"))?;
            Ok(mcp_tool_result(
                &get_alignment_review(state, ctx, key).await?,
            )?)
        }
        "alignment.submit" => {
            ensure_scope(ctx, "alignment:write").map_err(anyhow_from_tracker)?;
            let key = args
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("key is required"))?
                .to_string();
            let input: AlignmentSubmitInput = serde_json::from_value(args)?;
            Ok(mcp_tool_result(
                &submit_alignment_review(state, ctx, &key, input).await?,
            )?)
        }
        "alignment.decide" => {
            ensure_scope(ctx, "alignment:write").map_err(anyhow_from_tracker)?;
            let key = args
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("key is required"))?
                .to_string();
            let input: AlignmentDecisionInput = serde_json::from_value(args)?;
            Ok(mcp_tool_result(
                &decide_alignment_review(state, ctx, &key, input).await?,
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

fn mcp_tool_result<T: Serialize>(value: &T) -> Result<CallToolResult> {
    let structured = serde_json::to_value(value)?;
    Ok(CallToolResult::structured(structured))
}

async fn mcp_resource_read(
    state: &AppState,
    ctx: &AuthContext,
    uri: &str,
) -> Result<ReadResourceResult> {
    if uri == "issue-tracker://me" {
        return Ok(resource_result(
            uri,
            serde_json::to_string(&current_identity_view(state, ctx).await?)?,
        ));
    }
    if uri == "issue-tracker://workspace" {
        ensure_scope(ctx, "project:read").map_err(anyhow_from_tracker)?;
        let row = sqlx::query("SELECT name FROM workspaces WHERE workspace_id = ?1")
            .bind(&ctx.workspace_id)
            .fetch_one(&state.pool)
            .await?;
        return Ok(resource_result(
            uri,
            serde_json::to_string(&json!({"name": row.try_get::<String, _>("name")?}))?,
        ));
    }
    if uri == "issue-tracker://config" {
        ensure_scope(ctx, "config:read").map_err(anyhow_from_tracker)?;
        return Ok(resource_result(uri, serde_json::to_string(&*state.config)?));
    }
    if let Some(key) = uri.strip_prefix("issue-tracker://issue/") {
        ensure_scope(ctx, "issue:read").map_err(anyhow_from_tracker)?;
        if let Some(key) = key.strip_suffix("/comments") {
            let query = ListQuery::default_for_resource();
            return Ok(resource_result(
                uri,
                serde_json::to_string(&list_comments(state, ctx, key, &query).await?)?,
            ));
        }
        if let Some(key) = key.strip_suffix("/events") {
            ensure_scope(ctx, "event:read").map_err(anyhow_from_tracker)?;
            let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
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
            return Ok(resource_result(
                uri,
                serde_json::to_string(
                    &list_events(&state.pool, ctx, Some(&issue.issue_id), &query).await?,
                )?,
            ));
        }
        let key = key.split('/').next().unwrap_or(key);
        return Ok(resource_result(
            uri,
            serde_json::to_string(&get_issue_view(&state.pool, key, ctx).await?)?,
        ));
    }
    if let Some(key) = uri.strip_prefix("issue-tracker://project/") {
        ensure_scope(ctx, "project:read").map_err(anyhow_from_tracker)?;
        ensure_project_allowed(ctx, key).map_err(anyhow_from_tracker)?;
        return Ok(resource_result(
            uri,
            serde_json::to_string(&get_project_view(&state.pool, &ctx.workspace_id, key).await?)?,
        ));
    }
    if let Some(handle) = uri.strip_prefix("issue-tracker://actor/") {
        ensure_scope(ctx, "actor:read").map_err(anyhow_from_tracker)?;
        return Ok(resource_result(
            uri,
            serde_json::to_string(&get_actor_view(&state.pool, handle).await?)?,
        ));
    }
    if uri.starts_with("issue-tracker://query/issues") {
        let query = mcp_issue_query_from_uri(uri)?;
        return Ok(resource_result(
            uri,
            serde_json::to_string(&list_issues(state, ctx, &query).await?)?,
        ));
    }
    Ok(ReadResourceResult::new(Vec::new()))
}

fn resource_result(uri: &str, text: String) -> ReadResourceResult {
    ReadResourceResult::new(vec![ResourceContents::TextResourceContents {
        uri: uri.to_string(),
        mime_type: Some("application/json".to_string()),
        text,
        meta: None,
    }])
}
