use super::*;

pub(crate) async fn serve_http(mut state: AppState, addr: SocketAddr) -> Result<()> {
    state.bind_addr = Some(addr);
    let state = Arc::new(state);
    let app = Router::new()
        .route("/mcp", get(http_mcp_get).post(http_mcp_post))
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/openapi.json", get(openapi))
        .route("/api/v1/workspace", get(http_workspace))
        .route(
            "/api/v1/projects",
            get(http_list_projects).post(http_create_project),
        )
        .route(
            "/api/v1/projects/:project_key",
            get(http_get_project).patch(http_update_project),
        )
        .route(
            "/api/v1/projects/:project_key/archive",
            post(http_archive_project),
        )
        .route(
            "/api/v1/issues",
            get(http_list_issues).post(http_create_issue),
        )
        .route(
            "/api/v1/issues/:issue_key",
            get(http_get_issue).patch(http_update_issue),
        )
        .route("/api/v1/issues/:issue_key/status", post(http_change_status))
        .route("/api/v1/issues/:issue_key/assign", post(http_assign_issue))
        .route(
            "/api/v1/issues/:issue_key/archive",
            post(http_archive_issue),
        )
        .route(
            "/api/v1/issues/:issue_key/external",
            post(http_set_external),
        )
        .route(
            "/api/v1/issues/:issue_key/comments",
            get(http_list_comments).post(http_add_comment),
        )
        .route("/api/v1/comments/:comment_id", patch(http_update_comment))
        .route(
            "/api/v1/comments/:comment_id/archive",
            post(http_archive_comment),
        )
        .route(
            "/api/v1/labels",
            get(http_list_labels).post(http_create_label),
        )
        .route("/api/v1/issues/:issue_key/labels", post(http_add_label))
        .route(
            "/api/v1/issues/:issue_key/labels/:label_name",
            delete(http_remove_label),
        )
        .route(
            "/api/v1/issues/:issue_key/links",
            get(http_list_links).post(http_link_issue),
        )
        .route(
            "/api/v1/actors",
            get(http_list_actors).post(http_create_actor),
        )
        .route("/api/v1/actors/:handle", get(http_get_actor))
        .route("/api/v1/actors/:handle/disable", post(http_disable_actor))
        .route(
            "/api/v1/tokens",
            get(http_list_tokens).post(http_create_token),
        )
        .route("/api/v1/tokens/:token_id/revoke", post(http_revoke_token))
        .route("/api/v1/events", get(http_list_events))
        .route(
            "/api/v1/issues/:issue_key/events",
            get(http_list_issue_events),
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

async fn http_mcp_get() -> impl IntoResponse {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        Json(json!({
            "error": {
                "code": "method_not_allowed",
                "message": "MCP SSE streams are not supported; use POST /mcp",
                "details": {}
            }
        })),
    )
}

async fn http_mcp_post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> impl IntoResponse {
    if let Err(err) = validate_mcp_origin(&state, &headers) {
        return err.into_response();
    }
    let ctx = match require_auth_any(&state, &headers).await {
        Ok(ctx) => ctx,
        Err(err) => return err.into_response(),
    };
    Json(handle_mcp_request(&state, &ctx, input).await).into_response()
}

fn validate_mcp_origin(
    state: &AppState,
    headers: &HeaderMap,
) -> std::result::Result<(), IssueTrackerError> {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return Ok(());
    };
    let url = url::Url::parse(origin).map_err(|_| IssueTrackerError::Forbidden {
        required: "valid Origin header".to_string(),
    })?;
    let Some(host) = url.host_str() else {
        return Err(IssueTrackerError::Forbidden {
            required: "valid Origin host".to_string(),
        });
    };
    if matches!(host, "localhost" | "127.0.0.1" | "::1") {
        return Ok(());
    }
    if let Some(request_host) = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .and_then(|host| host.split(':').next())
    {
        if host == request_host {
            return Ok(());
        }
    }
    if let Some(addr) = state.bind_addr {
        if host == addr.ip().to_string() {
            return Ok(());
        }
    }
    Err(IssueTrackerError::Forbidden {
        required: "trusted MCP Origin".to_string(),
    })
}

async fn http_workspace(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> HttpResult<Value> {
    let _ctx = require_auth(&state, &headers, "project:read").await?;
    let row = sqlx::query("SELECT w.workspace_id, w.name, p.key default_project FROM workspaces w LEFT JOIN projects p ON p.project_id = w.default_project_id LIMIT 1")
        .fetch_one(&state.pool).await?;
    Ok(Json(json!({
        "id": row.try_get::<String, _>("workspace_id")?,
        "name": row.try_get::<String, _>("name")?,
        "default_project": row.try_get::<Option<String>, _>("default_project")?,
    })))
}

async fn http_list_projects(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> HttpResult<Page<ProjectView>> {
    let _ctx = require_auth(&state, &headers, "project:read").await?;
    let (limit, offset) = page_params(&query)?;
    let rows = sqlx::query("SELECT * FROM projects ORDER BY key ASC LIMIT ?1 OFFSET ?2")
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

async fn http_create_project(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<CreateProjectInput>,
) -> HttpResult<ProjectView> {
    let ctx = require_auth(&state, &headers, "project:manage").await?;
    let project = create_project(&state, &ctx, input).await?;
    Ok(Json(project))
}

async fn http_get_project(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(project_key): AxumPath<String>,
) -> HttpResult<ProjectView> {
    let _ctx = require_auth(&state, &headers, "project:read").await?;
    Ok(Json(get_project_view(&state.pool, &project_key).await?))
}

async fn http_update_project(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(project_key): AxumPath<String>,
    Json(input): Json<UpdateProjectInput>,
) -> HttpResult<ProjectView> {
    let ctx = require_auth(&state, &headers, "project:manage").await?;
    let project = update_project(&state, &ctx, &project_key, input).await?;
    Ok(Json(project))
}

async fn http_archive_project(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(project_key): AxumPath<String>,
) -> HttpResult<ProjectView> {
    let ctx = require_auth(&state, &headers, "project:manage").await?;
    let project = update_project(
        &state,
        &ctx,
        &project_key,
        UpdateProjectInput {
            name: None,
            status: Some("archived".to_string()),
            metadata: None,
        },
    )
    .await?;
    Ok(Json(project))
}

async fn http_list_issues(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> HttpResult<Page<IssueView>> {
    let ctx = require_auth(&state, &headers, "issue:read").await?;
    Ok(Json(list_issues(&state, &ctx, &query).await?))
}

async fn http_create_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<CreateIssueInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth(&state, &headers, "issue:create").await?;
    Ok(Json(create_issue(&state, &ctx, input).await?))
}

async fn http_get_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
) -> HttpResult<IssueView> {
    let ctx = require_auth(&state, &headers, "issue:read").await?;
    Ok(Json(get_issue_view(&state.pool, &issue_key, &ctx).await?))
}

async fn http_update_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
    Json(input): Json<UpdateIssueInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth(&state, &headers, "issue:update").await?;
    Ok(Json(update_issue(&state, &ctx, &issue_key, input).await?))
}

async fn http_change_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
    Json(input): Json<StatusInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth(&state, &headers, "issue:status").await?;
    Ok(Json(change_status(&state, &ctx, &issue_key, input).await?))
}

async fn http_assign_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
    Json(input): Json<AssignInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth(&state, &headers, "issue:assign").await?;
    Ok(Json(assign_issue(&state, &ctx, &issue_key, input).await?))
}

async fn http_archive_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
) -> HttpResult<IssueView> {
    let ctx = require_auth(&state, &headers, "issue:archive").await?;
    Ok(Json(archive_issue(&state, &ctx, &issue_key).await?))
}

async fn http_set_external(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
    Json(input): Json<ExternalInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth(&state, &headers, "external:write").await?;
    Ok(Json(
        set_external_refs(&state, &ctx, &issue_key, input.external).await?,
    ))
}

async fn http_list_comments(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
    Query(query): Query<ListQuery>,
) -> HttpResult<Page<CommentView>> {
    let ctx = require_auth(&state, &headers, "issue:read").await?;
    Ok(Json(list_comments(&state, &ctx, &issue_key, &query).await?))
}

async fn http_add_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
    Json(input): Json<CommentInput>,
) -> HttpResult<CommentView> {
    let ctx = require_auth(&state, &headers, "issue:comment").await?;
    Ok(Json(add_comment(&state, &ctx, &issue_key, input).await?))
}

async fn http_update_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(comment_id): AxumPath<String>,
    Json(input): Json<UpdateCommentInput>,
) -> HttpResult<CommentView> {
    let ctx = require_auth(&state, &headers, "issue:comment").await?;
    Ok(Json(
        update_comment(&state, &ctx, &comment_id, input).await?,
    ))
}

async fn http_archive_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(comment_id): AxumPath<String>,
) -> HttpResult<CommentView> {
    let ctx = require_auth(&state, &headers, "issue:comment").await?;
    Ok(Json(archive_comment(&state, &ctx, &comment_id).await?))
}

async fn http_list_labels(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> HttpResult<Page<LabelView>> {
    let _ctx = require_auth(&state, &headers, "label:read").await?;
    let rows = sqlx::query("SELECT * FROM labels ORDER BY name ASC")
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

async fn http_create_label(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<LabelInput>,
) -> HttpResult<LabelView> {
    let ctx = require_auth(&state, &headers, "label:manage").await?;
    Ok(Json(create_label(&state, &ctx, input).await?))
}

async fn http_add_label(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
    Json(input): Json<IssueLabelInput>,
) -> HttpResult<IssueView> {
    let ctx = require_auth(&state, &headers, "issue:update").await?;
    Ok(Json(
        add_label_to_issue(&state, &ctx, &issue_key, &input.label).await?,
    ))
}

async fn http_remove_label(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((issue_key, label_name)): AxumPath<(String, String)>,
) -> HttpResult<IssueView> {
    let ctx = require_auth(&state, &headers, "issue:update").await?;
    Ok(Json(
        remove_label_from_issue(&state, &ctx, &issue_key, &label_name).await?,
    ))
}

async fn http_list_links(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
) -> HttpResult<Vec<LinkView>> {
    let ctx = require_auth(&state, &headers, "issue:read").await?;
    Ok(Json(list_links(&state, &ctx, &issue_key).await?))
}

async fn http_link_issue(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
    Json(input): Json<LinkInput>,
) -> HttpResult<LinkView> {
    let ctx = require_auth(&state, &headers, "issue:link").await?;
    Ok(Json(link_issue(&state, &ctx, &issue_key, input).await?))
}

async fn http_list_actors(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> HttpResult<Page<ActorView>> {
    let _ctx = require_auth(&state, &headers, "actor:read").await?;
    Ok(Json(Page {
        items: list_actors(&state).await?,
        next_cursor: None,
    }))
}

async fn http_create_actor(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<ActorCreateArgs>,
) -> HttpResult<ActorView> {
    let ctx = require_auth(&state, &headers, "actor:manage").await?;
    Ok(Json(create_actor(&state, &input, Some(&ctx)).await?))
}

async fn http_get_actor(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(handle): AxumPath<String>,
) -> HttpResult<ActorView> {
    let _ctx = require_auth(&state, &headers, "actor:read").await?;
    Ok(Json(get_actor_view(&state.pool, &handle).await?))
}

async fn http_disable_actor(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(handle): AxumPath<String>,
) -> HttpResult<ActorView> {
    let _ctx = require_auth(&state, &headers, "actor:manage").await?;
    Ok(Json(disable_actor(&state, &handle).await?))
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

async fn http_list_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> HttpResult<Page<EventView>> {
    let ctx = require_auth(&state, &headers, "event:read").await?;
    authorize(&state.pool, &ctx, Action::EventRead, None, None)
        .await
        .map_err(anyhow_from_tracker)?;
    Ok(Json(list_events(&state.pool, &ctx, None, &query).await?))
}

async fn http_list_issue_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(issue_key): AxumPath<String>,
    Query(query): Query<ListQuery>,
) -> HttpResult<Page<EventView>> {
    let ctx = require_auth(&state, &headers, "event:read").await?;
    let issue = issue_lookup(&state.pool, &issue_key).await?;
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
    let _ctx = require_auth(&state, &headers, "config:write").await?;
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
    Ok(Json(apply_config(&state, &cfg, dry_run).await?))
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
    let _ctx = require_auth(&state, &headers, "export:run").await?;
    Ok(Json(export_manifest(&state).await?))
}

async fn http_export_jsonl(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> HttpResult<Value> {
    let _ctx = require_auth(&state, &headers, "export:run").await?;
    let issues: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM issues")
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(json!({"format": "jsonl", "issues": issues})))
}
