use super::*;

pub(crate) async fn serve_http(mut state: AppState, addr: SocketAddr) -> Result<()> {
    state.bind_addr = Some(addr);
    let state = Arc::new(state);
    let mcp = mcp_service(state.clone());
    let app = Router::new()
        .nest_service("/mcp", mcp)
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/openapi.json", get(openapi))
        .route("/api/v1/auth/me", get(http_auth_me))
        .route(
            "/api/v1/workspaces",
            get(http_list_workspaces).post(http_create_workspace),
        )
        .route("/api/v1/workspaces/:workspace", get(http_get_workspace))
        .route(
            "/api/v1/workspaces/:workspace/projects",
            get(http_list_workspace_projects).post(http_create_workspace_project),
        )
        .route(
            "/api/v1/workspaces/:workspace/projects/:project_key",
            get(http_get_workspace_project).patch(http_update_workspace_project),
        )
        .route(
            "/api/v1/workspaces/:workspace/projects/:project_key/archive",
            post(http_archive_workspace_project),
        )
        .route(
            "/api/v1/workspaces/:workspace/users",
            get(http_list_workspace_users).post(http_create_workspace_user),
        )
        .route(
            "/api/v1/workspaces/:workspace/actors",
            get(http_list_workspace_actors).post(http_create_workspace_actor),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues",
            get(http_list_workspace_issues).post(http_create_workspace_issue),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key",
            get(http_get_workspace_issue).patch(http_update_workspace_issue),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/assign",
            post(http_assign_workspace_issue),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/status",
            post(http_change_workspace_status),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/archive",
            post(http_archive_workspace_issue),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/external",
            post(http_set_workspace_external),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/alignment",
            get(http_get_workspace_alignment).put(http_submit_workspace_alignment),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/alignment/decision",
            post(http_decide_workspace_alignment),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/comments",
            get(http_list_workspace_comments).post(http_add_workspace_comment),
        )
        .route(
            "/api/v1/workspaces/:workspace/comments/:comment_id",
            patch(http_update_workspace_comment),
        )
        .route(
            "/api/v1/workspaces/:workspace/comments/:comment_id/archive",
            post(http_archive_workspace_comment),
        )
        .route(
            "/api/v1/workspaces/:workspace/labels",
            get(http_list_workspace_labels).post(http_create_workspace_label),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/labels",
            post(http_add_workspace_label),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/labels/:label_name",
            delete(http_remove_workspace_label),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/links",
            get(http_list_workspace_links).post(http_link_workspace_issue),
        )
        .route(
            "/api/v1/workspaces/:workspace/actors/:handle",
            get(http_get_workspace_actor),
        )
        .route(
            "/api/v1/workspaces/:workspace/actors/:handle/disable",
            post(http_disable_workspace_actor),
        )
        .route(
            "/api/v1/tokens",
            get(http_list_tokens).post(http_create_token),
        )
        .route("/api/v1/tokens/:token_id/revoke", post(http_revoke_token))
        .route(
            "/api/v1/workspaces/:workspace/events",
            get(http_list_workspace_events),
        )
        .route(
            "/api/v1/workspaces/:workspace/issues/:issue_key/events",
            get(http_list_workspace_issue_events),
        )
        .route("/api/v1/config", get(http_get_config))
        .route("/api/v1/config/validate", post(http_validate_config))
        .route("/api/v1/config/apply", post(http_apply_config))
        .route("/api/v1/import/preview", post(http_import_preview))
        .route("/api/v1/import/run", post(http_import_run))
        .route("/api/v1/export/issuepack", post(http_export_issuepack))
        .route("/api/v1/export/jsonl", post(http_export_jsonl))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state);
    let listener = TcpListener::bind(addr).await?;
    info!(%addr, "HTTP server listening");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn healthz() -> Json<Value> {
    Json(json!({"ok": true}))
}

async fn readyz(
    State(state): State<Arc<AppState>>,
) -> std::result::Result<Json<Value>, IssueTrackerError> {
    sqlx::query("SELECT 1").execute(&state.pool).await?;
    Ok(Json(
        json!({"ready": true, "workspace": state.workspace.root}),
    ))
}

async fn openapi() -> Json<Value> {
    Json(openapi_doc())
}

async fn http_auth_me(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> HttpResult<CurrentIdentityView> {
    let ctx = require_auth_any(&state, &headers).await?;
    Ok(Json(current_identity_view(&state, &ctx).await?))
}

async fn http_list_workspaces(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> HttpResult<Page<WorkspaceView>> {
    let _ctx = require_auth(&state, &headers, "project:read").await?;
    Ok(Json(Page {
        items: list_workspaces(&state.pool).await?,
        next_cursor: None,
    }))
}

async fn http_create_workspace(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<WorkspaceCreateArgs>,
) -> HttpResult<WorkspaceView> {
    let ctx = require_auth(&state, &headers, "project:manage").await?;
    authorize(&state.pool, &ctx, Action::ProjectManage, None, None)
        .await
        .map_err(anyhow_from_tracker)?;
    Ok(Json(create_workspace(&state, &input, Some(&ctx)).await?))
}

async fn http_get_workspace(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
) -> HttpResult<WorkspaceView> {
    let _ctx = require_auth_in_workspace(&state, &headers, "project:read", &workspace).await?;
    Ok(Json(get_workspace_view(&state.pool, &workspace).await?))
}

async fn http_list_workspace_projects(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
    Query(query): Query<ListQuery>,
) -> HttpResult<Page<ProjectView>> {
    let ctx = require_auth_in_workspace(&state, &headers, "project:read", &workspace).await?;
    let (limit, offset) = page_params(&query)?;
    let rows = sqlx::query(
        "SELECT * FROM projects WHERE workspace_id = ?1 ORDER BY key ASC LIMIT ?2 OFFSET ?3",
    )
    .bind(&ctx.workspace_id)
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;
    let (rows, next_cursor) = trim_page(rows, limit, offset);
    let items = rows
        .into_iter()
        .map(project_from_row)
        .collect::<Result<Vec<_>>>()?;
    Ok(Json(Page { items, next_cursor }))
}

async fn http_create_workspace_project(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
    Json(input): Json<CreateProjectInput>,
) -> HttpResult<ProjectView> {
    let ctx = require_auth_in_workspace(&state, &headers, "project:manage", &workspace).await?;
    Ok(Json(create_project(&state, &ctx, input).await?))
}

async fn http_get_workspace_project(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, project_key)): AxumPath<(String, String)>,
) -> HttpResult<ProjectView> {
    let ctx = require_auth_in_workspace(&state, &headers, "project:read", &workspace).await?;
    Ok(Json(
        get_project_view(&state.pool, &ctx.workspace_id, &project_key).await?,
    ))
}

async fn http_update_workspace_project(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, project_key)): AxumPath<(String, String)>,
    Json(input): Json<UpdateProjectInput>,
) -> HttpResult<ProjectView> {
    let ctx = require_auth_in_workspace(&state, &headers, "project:manage", &workspace).await?;
    Ok(Json(
        update_project(&state, &ctx, &project_key, input).await?,
    ))
}

async fn http_archive_workspace_project(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, project_key)): AxumPath<(String, String)>,
) -> HttpResult<ProjectView> {
    let ctx = require_auth_in_workspace(&state, &headers, "project:manage", &workspace).await?;
    Ok(Json(
        update_project(
            &state,
            &ctx,
            &project_key,
            UpdateProjectInput {
                name: None,
                status: Some("archived".to_string()),
                metadata: None,
            },
        )
        .await?,
    ))
}

async fn http_list_workspace_issues(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
    Query(query): Query<ListQuery>,
) -> HttpResult<Page<IssueView>> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:read", &workspace).await?;
    Ok(Json(list_issues(&state, &ctx, &query).await?))
}

async fn http_create_workspace_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
    Json(input): Json<CreateIssueInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:create", &workspace).await?;
    Ok(Json(create_issue(&state, &ctx, input).await?))
}

async fn http_get_workspace_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((_workspace, issue_key)): AxumPath<(String, String)>,
) -> HttpResult<IssueView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:read", &_workspace).await?;
    Ok(Json(get_issue_view(&state.pool, &issue_key, &ctx).await?))
}

async fn http_update_workspace_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Json(input): Json<UpdateIssueInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:update", &workspace).await?;
    Ok(Json(update_issue(&state, &ctx, &issue_key, input).await?))
}

async fn http_assign_workspace_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Json(input): Json<AssignInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:assign", &workspace).await?;
    Ok(Json(assign_issue(&state, &ctx, &issue_key, input).await?))
}

async fn http_change_workspace_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Json(input): Json<StatusInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:status", &workspace).await?;
    Ok(Json(change_status(&state, &ctx, &issue_key, input).await?))
}

async fn http_archive_workspace_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
) -> HttpResult<IssueView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:archive", &workspace).await?;
    Ok(Json(archive_issue(&state, &ctx, &issue_key).await?))
}

async fn http_set_workspace_external(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Json(input): Json<ExternalInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth_in_workspace(&state, &headers, "external:write", &workspace).await?;
    Ok(Json(
        set_external_refs(&state, &ctx, &issue_key, input.external).await?,
    ))
}

async fn http_get_workspace_alignment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
) -> HttpResult<AlignmentReviewView> {
    let ctx = require_auth_in_workspace(&state, &headers, "alignment:read", &workspace).await?;
    Ok(Json(get_alignment_review(&state, &ctx, &issue_key).await?))
}

async fn http_submit_workspace_alignment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Json(input): Json<AlignmentSubmitInput>,
) -> HttpResult<AlignmentReviewView> {
    let ctx = require_auth_in_workspace(&state, &headers, "alignment:write", &workspace).await?;
    Ok(Json(
        submit_alignment_review(&state, &ctx, &issue_key, input).await?,
    ))
}

async fn http_decide_workspace_alignment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Json(input): Json<AlignmentDecisionInput>,
) -> HttpResult<AlignmentReviewView> {
    let ctx = require_auth_in_workspace(&state, &headers, "alignment:write", &workspace).await?;
    Ok(Json(
        decide_alignment_review(&state, &ctx, &issue_key, input).await?,
    ))
}

async fn http_list_workspace_comments(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Query(query): Query<ListQuery>,
) -> HttpResult<Page<CommentView>> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:read", &workspace).await?;
    Ok(Json(list_comments(&state, &ctx, &issue_key, &query).await?))
}

async fn http_add_workspace_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Json(input): Json<CommentInput>,
) -> HttpResult<CommentView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:comment", &workspace).await?;
    Ok(Json(add_comment(&state, &ctx, &issue_key, input).await?))
}

async fn http_update_workspace_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, comment_id)): AxumPath<(String, String)>,
    Json(input): Json<UpdateCommentInput>,
) -> HttpResult<CommentView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:comment", &workspace).await?;
    Ok(Json(
        update_comment(&state, &ctx, &comment_id, input).await?,
    ))
}

async fn http_archive_workspace_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, comment_id)): AxumPath<(String, String)>,
) -> HttpResult<CommentView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:comment", &workspace).await?;
    Ok(Json(archive_comment(&state, &ctx, &comment_id).await?))
}

async fn http_list_workspace_labels(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
) -> HttpResult<Page<LabelView>> {
    let ctx = require_auth_in_workspace(&state, &headers, "label:read", &workspace).await?;
    let rows = sqlx::query("SELECT * FROM labels WHERE workspace_id = ?1 ORDER BY name ASC")
        .bind(&ctx.workspace_id)
        .fetch_all(&state.pool)
        .await?;
    let items = rows
        .into_iter()
        .map(label_from_row)
        .collect::<Result<Vec<_>>>()?;
    Ok(Json(Page {
        items,
        next_cursor: None,
    }))
}

async fn http_create_workspace_label(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
    Json(input): Json<LabelInput>,
) -> HttpResult<LabelView> {
    let ctx = require_auth_in_workspace(&state, &headers, "label:manage", &workspace).await?;
    Ok(Json(create_label(&state, &ctx, input).await?))
}

async fn http_add_workspace_label(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Json(input): Json<IssueLabelInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:update", &workspace).await?;
    Ok(Json(
        add_label_to_issue(&state, &ctx, &issue_key, &input.label).await?,
    ))
}

async fn http_remove_workspace_label(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key, label_name)): AxumPath<(String, String, String)>,
) -> HttpResult<IssueView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:update", &workspace).await?;
    Ok(Json(
        remove_label_from_issue(&state, &ctx, &issue_key, &label_name).await?,
    ))
}

async fn http_list_workspace_links(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
) -> HttpResult<Vec<LinkView>> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:read", &workspace).await?;
    Ok(Json(list_links(&state, &ctx, &issue_key).await?))
}

async fn http_link_workspace_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Json(input): Json<LinkInput>,
) -> HttpResult<LinkView> {
    let ctx = require_auth_in_workspace(&state, &headers, "issue:link", &workspace).await?;
    Ok(Json(link_issue(&state, &ctx, &issue_key, input).await?))
}

async fn http_list_workspace_users(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
) -> HttpResult<Page<UserView>> {
    let ctx = require_auth_in_workspace(&state, &headers, "actor:read", &workspace).await?;
    Ok(Json(Page {
        items: list_users(&state.pool, &ctx.workspace_id).await?,
        next_cursor: None,
    }))
}

async fn http_create_workspace_user(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
    Json(mut input): Json<UserCreateArgs>,
) -> HttpResult<UserView> {
    let ctx = require_auth_in_workspace(&state, &headers, "actor:manage", &workspace).await?;
    input.target_workspace = Some(workspace);
    Ok(Json(create_user(&state, &input, Some(&ctx)).await?))
}

async fn http_list_workspace_actors(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
) -> HttpResult<Page<ActorView>> {
    let ctx = require_auth_in_workspace(&state, &headers, "actor:read", &workspace).await?;
    Ok(Json(Page {
        items: list_actors(&state, &ctx.workspace_id).await?,
        next_cursor: None,
    }))
}

async fn http_create_workspace_actor(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
    Json(mut input): Json<ActorCreateArgs>,
) -> HttpResult<ActorView> {
    let ctx = require_auth_in_workspace(&state, &headers, "actor:manage", &workspace).await?;
    input.target_workspace = Some(workspace);
    Ok(Json(create_actor(&state, &input, Some(&ctx)).await?))
}

async fn http_get_workspace_actor(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, handle)): AxumPath<(String, String)>,
) -> HttpResult<ActorView> {
    let ctx = require_auth_in_workspace(&state, &headers, "actor:read", &workspace).await?;
    Ok(Json(
        get_actor_view_in_workspace(&state.pool, &ctx.workspace_id, &handle).await?,
    ))
}

async fn http_disable_workspace_actor(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, handle)): AxumPath<(String, String)>,
) -> HttpResult<ActorView> {
    let ctx = require_auth_in_workspace(&state, &headers, "actor:manage", &workspace).await?;
    Ok(Json(
        disable_actor_in_workspace(&state, &ctx.workspace_id, &handle).await?,
    ))
}

async fn http_list_tokens(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> HttpResult<Page<TokenSummary>> {
    let ctx = require_auth(&state, &headers, "token:manage").await?;
    Ok(Json(Page {
        items: list_tokens_for_http(&state, &ctx).await?,
        next_cursor: None,
    }))
}

async fn http_create_token(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<TokenCreateArgs>,
) -> HttpResult<CreatedToken> {
    let ctx = require_auth(&state, &headers, "token:manage").await?;
    Ok(Json(create_token(&state, &input, Some(&ctx)).await?))
}

async fn http_revoke_token(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(token_id): AxumPath<String>,
) -> HttpResult<TokenSummary> {
    let ctx = require_auth(&state, &headers, "token:manage").await?;
    Ok(Json(revoke_token(&state, &token_id, Some(&ctx)).await?))
}

async fn http_list_workspace_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(workspace): AxumPath<String>,
    Query(query): Query<ListQuery>,
) -> HttpResult<Page<EventView>> {
    let ctx = require_auth_in_workspace(&state, &headers, "event:read", &workspace).await?;
    authorize(&state.pool, &ctx, Action::EventRead, None, None)
        .await
        .map_err(anyhow_from_tracker)?;
    Ok(Json(list_events(&state.pool, &ctx, None, &query).await?))
}

async fn http_list_workspace_issue_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((workspace, issue_key)): AxumPath<(String, String)>,
    Query(query): Query<ListQuery>,
) -> HttpResult<Page<EventView>> {
    let ctx = require_auth_in_workspace(&state, &headers, "event:read", &workspace).await?;
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, &issue_key).await?;
    ensure_project_allowed(&ctx, &issue.project_key)?;
    Ok(Json(
        list_events(&state.pool, &ctx, Some(&issue.issue_id), &query).await?,
    ))
}

async fn http_get_config(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> HttpResult<ConfigFile> {
    let _ctx = require_auth(&state, &headers, "config:read").await?;
    Ok(Json((*state.config).clone()))
}

async fn http_validate_config(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<ConfigFile>,
) -> HttpResult<Value> {
    let _ctx = require_auth(&state, &headers, "config:read").await?;
    Ok(Json(validate_config(&input)))
}

async fn http_apply_config(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> HttpResult<Value> {
    let ctx = require_auth(&state, &headers, "config:write").await?;
    let dry_run = input
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let cfg = if let Some(config) = input.get("config") {
        serde_json::from_value(config.clone()).map_err(|err| IssueTrackerError::Config {
            message: err.to_string(),
        })?
    } else {
        (*state.config).clone()
    };
    Ok(Json(
        apply_config(&state, &cfg, dry_run, &ctx.workspace_id).await?,
    ))
}

async fn http_import_preview(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> HttpResult<Value> {
    let ctx = require_auth(&state, &headers, "import:run").await?;
    let items = parse_http_import_items(input)?;
    for item in &items {
        validate_create_issue_input(&state, &ctx, item).await?;
    }
    Ok(Json(
        json!({"valid": true, "count": items.len(), "errors": []}),
    ))
}

async fn http_import_run(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> HttpResult<Value> {
    let ctx = require_auth(&state, &headers, "import:run").await?;
    let items = parse_http_import_items(input)?;
    let mut prepared = Vec::with_capacity(items.len());
    for item in &items {
        prepared.push(prepare_create_issue_input(&state, &ctx, item).await?);
    }
    let mut created = 0;
    let mut tx = state.pool.begin().await?;
    for (issue, prepared) in items.into_iter().zip(prepared.iter()) {
        create_issue_tx(&state, &ctx, issue, prepared, &mut tx).await?;
        created += 1;
    }
    tx.commit().await?;
    Ok(Json(json!({"created": created})))
}

fn parse_http_import_items(
    input: Value,
) -> std::result::Result<Vec<CreateIssueInput>, IssueTrackerError> {
    let items = input
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| IssueTrackerError::Import {
            message: "items must be a non-empty array".to_string(),
        })?;
    if items.is_empty() {
        return Err(IssueTrackerError::Import {
            message: "items must be a non-empty array".to_string(),
        });
    }
    items
        .iter()
        .map(|item| {
            serde_json::from_value(item.clone()).map_err(|err| IssueTrackerError::Import {
                message: err.to_string(),
            })
        })
        .collect()
}

async fn http_export_issuepack(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> HttpResult<Value> {
    let ctx = require_auth(&state, &headers, "export:run").await?;
    Ok(Json(
        export_manifest(&state, &ctx.workspace_id, &ctx.project_allowlist).await?,
    ))
}

async fn http_export_jsonl(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> HttpResult<Value> {
    let ctx = require_auth(&state, &headers, "export:run").await?;
    let mut qb: QueryBuilder<'_, Sqlite> = QueryBuilder::new(
        "SELECT COUNT(*) FROM issues i JOIN projects p ON p.project_id = i.project_id WHERE p.workspace_id = ",
    );
    qb.push_bind(&ctx.workspace_id);
    if !ctx.project_allowlist.is_empty() {
        qb.push(" AND p.key IN (");
        let mut separated = qb.separated(", ");
        for project in &ctx.project_allowlist {
            separated.push_bind(project);
        }
        separated.push_unseparated(")");
    }
    let issues: i64 = qb.build_query_scalar().fetch_one(&state.pool).await?;
    Ok(Json(json!({"format": "jsonl", "issues": issues})))
}
