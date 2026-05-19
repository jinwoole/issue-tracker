#![recursion_limit = "256"]

use anyhow::{anyhow, Context, Result};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use clap::{Args, Parser, Subcommand, ValueEnum};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use sqlx::sqlite::SqliteRow;
use sqlx::{QueryBuilder, Row, Sqlite, SqlitePool, Transaction};
use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};
use tokio::net::TcpListener;
use tracing::info;
use tracing_subscriber::EnvFilter;
use ulid::Ulid;
use url::form_urlencoded;

mod http;
mod mcp;
mod openapi;
mod storage;
mod support;

use http::*;
use mcp::*;
use openapi::*;
use storage::*;
use support::*;

type HmacSha256 = Hmac<Sha256>;

#[derive(Parser)]
#[command(
    name = "issue-tracker",
    version,
    about = "A tiny issue engine for agents, automation, and humans.",
    long_about = "Issue Tracker is a headless issue engine packaged as one binary. Use it to initialize a local workspace, run the HTTP API and MCP server, manage actors and users, issue scoped tokens, inspect database state, and import or export issue data.",
    after_help = "Examples:
  issue-tracker init --name personal --project CORE
  issue-tracker serve --addr 127.0.0.1:8787
  issue-tracker actor create --workspace personal --kind service --handle ci-bot --name \"CI Bot\"
  issue-tracker token create --workspace personal --actor ci-bot --scope issue:read --scope issue:create

Run `issue-tracker <COMMAND> --help` for command-specific options."
)]
struct Cli {
    /// State directory that contains config, secret, and SQLite database files.
    #[arg(long, env = "ISSUE_TRACKER_STATE_DIR")]
    state_dir: Option<PathBuf>,
    /// SQLite database path. Defaults to the current workspace database.
    #[arg(long, global = true, env = "ISSUE_TRACKER_DATABASE_URL")]
    db: Option<PathBuf>,
    /// Print machine-readable JSON instead of human-oriented text.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(
        about = "Initialize a workspace on disk",
        long_about = "Create the `.issue-tracker` workspace directory, write the default configuration, initialize the SQLite database, create the first workspace/project, and provision the local system actor."
    )]
    Init(InitArgs),
    #[command(
        about = "Run the HTTP API and MCP server",
        long_about = "Start the single HTTP server. The same listener serves the REST API under `/api/v1/...` and the Streamable HTTP MCP endpoint at `POST /mcp`."
    )]
    Serve(ServeArgs),
    #[command(about = "Manage workspaces")]
    Workspace {
        #[command(subcommand)]
        command: WorkspaceCommand,
    },
    #[command(about = "Manage human users")]
    User {
        #[command(subcommand)]
        command: UserCommand,
    },
    #[command(about = "Validate, apply, or export workspace configuration")]
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    #[command(about = "Manage actors that perform tracked mutations")]
    Actor {
        #[command(subcommand)]
        command: ActorCommand,
    },
    #[command(about = "Create, list, or revoke scoped access tokens")]
    Token {
        #[command(subcommand)]
        command: TokenCommand,
    },
    #[command(about = "Inspect or migrate the SQLite database")]
    Db {
        #[command(subcommand)]
        command: DbCommand,
    },
    #[command(about = "Check database connectivity")]
    Health,
    #[command(about = "Preview or run issue data imports")]
    Import {
        #[command(subcommand)]
        command: ImportCommand,
    },
    #[command(about = "Export issue data")]
    Export {
        #[command(subcommand)]
        command: ExportCommand,
    },
    #[command(about = "Submit, read, and decide Agent Alignment Reviews")]
    Alignment {
        #[command(subcommand)]
        command: AlignmentCommand,
    },
}

#[derive(Args)]
struct InitArgs {
    /// Initial workspace name.
    #[arg(long, default_value = "default-workspace")]
    name: String,
    /// Initial project key to create in the workspace.
    #[arg(long, default_value = "CORE")]
    project: String,
}

#[derive(Args)]
struct ServeArgs {
    /// Address and port for the HTTP API and MCP server.
    #[arg(long, default_value = "127.0.0.1:8787")]
    addr: SocketAddr,
    /// Required when binding outside loopback. Protected API and MCP routes require bearer tokens;
    /// health and OpenAPI endpoints remain unauthenticated.
    #[arg(long, default_value_t = false)]
    require_token: bool,
}

#[derive(Subcommand)]
enum ConfigCommand {
    #[command(about = "Validate the workspace configuration file")]
    Validate,
    #[command(about = "Apply configuration-defined workspace resources")]
    Apply {
        /// Workspace name or id where configuration should be applied.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
        /// Show the planned configuration changes without writing them.
        #[arg(long)]
        dry_run: bool,
    },
    #[command(about = "Print the current workspace configuration")]
    Export,
}

#[derive(Subcommand)]
enum ActorCommand {
    #[command(about = "Create an actor")]
    Create(ActorCreateArgs),
    #[command(about = "List actors in the current workspace")]
    List {
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
    #[command(about = "Show one actor by handle")]
    Show {
        /// Actor handle.
        handle: String,
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
    #[command(about = "Disable an actor by handle")]
    Disable {
        /// Actor handle.
        handle: String,
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
    #[command(about = "Set an actor role for a workspace or project")]
    SetRole(ActorRoleArgs),
}

#[derive(Args, Deserialize)]
struct ActorCreateArgs {
    /// Actor kind.
    #[arg(long, value_enum)]
    kind: ActorKind,
    /// Stable actor handle used in tokens and audit events.
    #[arg(long)]
    handle: String,
    /// Human-readable display name.
    #[arg(long = "name")]
    display_name: String,
    /// Optional user handle to associate with this actor.
    #[arg(long)]
    user: Option<String>,
    /// Workspace name or id where the actor should be created.
    #[arg(long = "workspace", required = true)]
    target_workspace: Option<String>,
}

#[derive(Args, Deserialize)]
struct ActorRoleArgs {
    /// Actor handle.
    #[arg(long)]
    handle: String,
    /// Role name to assign.
    #[arg(long)]
    role: String,
    /// Optional project key or id for project-scoped membership.
    #[arg(long)]
    project: Option<String>,
    /// Workspace name or id where the role should be assigned.
    #[arg(long = "workspace", required = true)]
    target_workspace: Option<String>,
}

#[derive(Subcommand)]
enum WorkspaceCommand {
    #[command(about = "Create a workspace")]
    Create(WorkspaceCreateArgs),
    #[command(about = "List workspaces")]
    List,
    #[command(about = "Show one workspace by name or id")]
    Show {
        /// Workspace name or id.
        workspace: String,
    },
}

#[derive(Args, Deserialize)]
struct WorkspaceCreateArgs {
    /// Workspace name.
    #[arg(long)]
    name: String,
    /// Default project key to create with the workspace.
    #[arg(long, default_value = "CORE")]
    project: String,
}

#[derive(Subcommand)]
enum UserCommand {
    #[command(about = "Create a user in a workspace")]
    Create(UserCreateArgs),
    #[command(about = "List users in a workspace")]
    List {
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
    #[command(about = "Show one user by handle")]
    Show {
        /// User handle.
        handle: String,
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
    #[command(about = "Disable a user by handle")]
    Disable {
        /// User handle.
        handle: String,
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
}

#[derive(Args, Deserialize)]
struct UserCreateArgs {
    /// Stable user handle.
    #[arg(long)]
    handle: String,
    /// Human-readable display name.
    #[arg(long = "name")]
    display_name: String,
    /// Workspace name or id.
    #[arg(long = "workspace", required = true)]
    target_workspace: Option<String>,
}

#[derive(Subcommand)]
enum TokenCommand {
    #[command(about = "Create a scoped token for an actor")]
    Create(TokenCreateArgs),
    #[command(about = "List token metadata")]
    List {
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
    #[command(about = "Revoke a token by id")]
    Revoke {
        /// Token id from `token list` or token creation output.
        token_id: String,
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
}

#[derive(Args, Deserialize)]
struct TokenCreateArgs {
    /// Actor handle that will own the token.
    #[arg(long, required = true)]
    actor: Option<String>,
    /// Token display name.
    #[arg(long, default_value = "default")]
    name: String,
    /// Permission scope. Repeat this flag to add multiple scopes.
    #[arg(long = "scope")]
    scopes: Vec<String>,
    /// Project key or id. Repeat this flag to limit the token to multiple projects.
    #[arg(long = "project")]
    projects: Vec<String>,
    /// Expiration duration, such as `30d`, `12h`, or `45m`.
    #[arg(long)]
    expires_in: Option<String>,
    /// Workspace name or id.
    #[arg(long = "workspace", required = true)]
    target_workspace: Option<String>,
}

#[derive(Subcommand)]
enum DbCommand {
    #[command(about = "Print database table counts")]
    Status,
    #[command(about = "Run pending database migrations")]
    Migrate,
}

#[derive(Subcommand)]
enum ImportCommand {
    #[command(about = "Validate and summarize an import file")]
    Preview {
        /// Path to the JSONL or CSV import file.
        file: PathBuf,
    },
    #[command(about = "Import issues from a JSONL or CSV file")]
    Run {
        /// Path to the JSONL or CSV import file.
        file: PathBuf,
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
}

#[derive(Subcommand)]
enum ExportCommand {
    #[command(about = "Export an issuepack directory")]
    Issuepack {
        /// Output directory path.
        #[arg(long)]
        output: PathBuf,
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
    #[command(about = "Export issues as JSON Lines")]
    Jsonl {
        /// Output file path.
        #[arg(long)]
        output: PathBuf,
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
}

#[derive(Subcommand)]
enum AlignmentCommand {
    #[command(about = "Get an issue's Agent Alignment Review")]
    Get {
        /// Issue key, for example CORE-1.
        key: String,
        /// Workspace name or id.
        #[arg(long = "workspace", required = true)]
        target_workspace: Option<String>,
    },
    #[command(about = "Submit or update an Agent Alignment Review")]
    Submit(AlignmentSubmitArgs),
    #[command(about = "Record a human decision on an Agent Alignment Review")]
    Decide(AlignmentDecisionArgs),
}

#[derive(Args, Deserialize)]
struct AlignmentSubmitArgs {
    /// Issue key, for example CORE-1.
    key: String,
    /// Review summary.
    #[arg(long)]
    summary: String,
    /// Evidence JSON object.
    #[arg(long, default_value = "{}")]
    evidence: String,
    /// Notes JSON object for policy/ADR/docs/code consistency.
    #[arg(long, default_value = "{}")]
    notes: String,
    /// Workspace name or id.
    #[arg(long = "workspace", required = true)]
    target_workspace: Option<String>,
}

#[derive(Args, Deserialize)]
struct AlignmentDecisionArgs {
    /// Issue key, for example CORE-1.
    key: String,
    /// Decision: approved, changes_requested, rejected, or needs_review.
    #[arg(long)]
    decision: String,
    /// Decision rationale.
    #[arg(long)]
    rationale: Option<String>,
    /// Workspace name or id.
    #[arg(long = "workspace", required = true)]
    target_workspace: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ActorKind {
    Human,
    Agent,
    Service,
    System,
}

impl std::fmt::Display for ActorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let value = match self {
            ActorKind::Human => "human",
            ActorKind::Agent => "agent",
            ActorKind::Service => "service",
            ActorKind::System => "system",
        };
        f.write_str(value)
    }
}

impl FromStr for ActorKind {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "human" => Ok(Self::Human),
            "agent" => Ok(Self::Agent),
            "service" => Ok(Self::Service),
            "system" => Ok(Self::System),
            _ => Err(anyhow!("invalid actor kind: {s}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ConfigFile {
    workspace: WorkspaceConfig,
    defaults: DefaultsConfig,
    #[serde(default)]
    projects: BTreeMap<String, ProjectConfig>,
    #[serde(default)]
    statuses: BTreeMap<String, StatusConfig>,
    #[serde(default)]
    priorities: BTreeMap<String, PriorityConfig>,
    #[serde(default)]
    labels: BTreeMap<String, LabelConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WorkspaceConfig {
    name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DefaultsConfig {
    project: String,
    status: String,
    priority: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProjectConfig {
    name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StatusConfig {
    order: i64,
    category: String,
    closed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PriorityConfig {
    order: i64,
    label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LabelConfig {
    #[serde(default)]
    name: Option<String>,
    color: Option<String>,
    description: Option<String>,
}

#[derive(Clone)]
struct AppState {
    pool: SqlitePool,
    workspace: WorkspacePaths,
    config: Arc<ConfigFile>,
    secret: Arc<Vec<u8>>,
    bind_addr: Option<SocketAddr>,
}

#[derive(Debug, Clone)]
struct WorkspacePaths {
    root: PathBuf,
    config: PathBuf,
    db: PathBuf,
    secret: PathBuf,
}

#[derive(Debug, Clone)]
struct AuthContext {
    request_id: String,
    actor_id: String,
    actor_handle: String,
    actor_kind: ActorKind,
    workspace_id: String,
    workspace_name: String,
    token_id: Option<String>,
    scopes: HashSet<String>,
    project_allowlist: HashSet<String>,
    external: Value,
}

impl AuthContext {
    async fn with_workspace(&self, state: &AppState, workspace: Option<&str>) -> Result<Self> {
        let workspace_id = resolve_required_workspace_arg(&state.pool, workspace).await?;
        let workspace_name = get_workspace_name(&state.pool, &workspace_id).await?;
        let mut ctx = self.clone();
        ctx.workspace_id = workspace_id;
        ctx.workspace_name = workspace_name;
        ctx.request_id = new_id();
        Ok(ctx)
    }
}

#[derive(Debug, Serialize)]
struct CurrentIdentityView {
    actor: CurrentActorView,
    token: CurrentTokenView,
    workspace: CurrentWorkspaceView,
}

#[derive(Debug, Serialize)]
struct CurrentActorView {
    id: String,
    handle: String,
    display_name: String,
    kind: String,
    status: String,
}

#[derive(Debug, Serialize)]
struct CurrentTokenView {
    id: String,
    name: String,
    scopes: Vec<String>,
    project_allowlist: Vec<String>,
    expires_at: Option<String>,
    revoked_at: Option<String>,
    last_used_at: Option<String>,
}

#[derive(Debug, Serialize)]
struct CurrentWorkspaceView {
    id: String,
    name: String,
    default_project: Option<String>,
}

#[derive(Debug, Serialize)]
struct WorkspaceView {
    id: String,
    name: String,
    default_project: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
enum Action {
    IssueRead,
    IssueCreate,
    IssueUpdate,
    IssueComment,
    IssueStatus,
    IssueAssign,
    IssueLink,
    IssueArchive,
    LabelManage,
    ProjectManage,
    ConfigWrite,
    ActorManage,
    TokenManage,
    ImportRun,
    ExportRun,
    EventRead,
    ExternalWrite,
    AlignmentRead,
    AlignmentWrite,
}

impl Action {
    fn scope(self) -> &'static str {
        match self {
            Self::IssueRead => "issue:read",
            Self::IssueCreate => "issue:create",
            Self::IssueUpdate => "issue:update",
            Self::IssueComment => "issue:comment",
            Self::IssueStatus => "issue:status",
            Self::IssueAssign => "issue:assign",
            Self::IssueLink => "issue:link",
            Self::IssueArchive => "issue:archive",
            Self::LabelManage => "label:manage",
            Self::ProjectManage => "project:manage",
            Self::ConfigWrite => "config:write",
            Self::ActorManage => "actor:manage",
            Self::TokenManage => "token:manage",
            Self::ImportRun => "import:run",
            Self::ExportRun => "export:run",
            Self::EventRead => "event:read",
            Self::ExternalWrite => "external:write",
            Self::AlignmentRead => "alignment:read",
            Self::AlignmentWrite => "alignment:write",
        }
    }
}

#[derive(Debug, Serialize)]
struct Page<T> {
    items: Vec<T>,
    next_cursor: Option<String>,
}

#[derive(Debug, Serialize)]
struct ActorView {
    id: String,
    kind: String,
    handle: String,
    display_name: String,
    user: Option<UserLite>,
    status: String,
    created_at: String,
    updated_at: String,
    metadata: Value,
}

#[derive(Debug, Serialize)]
struct TokenSummary {
    id: String,
    actor: ActorLite,
    name: String,
    scopes: Vec<String>,
    project_allowlist: Vec<String>,
    created_at: String,
    expires_at: Option<String>,
    last_used_at: Option<String>,
    revoked_at: Option<String>,
}

#[derive(Debug, Serialize)]
struct CreatedToken {
    token: String,
    token_summary: TokenSummary,
    actor: ActorLite,
}

#[derive(Debug, Serialize, Clone)]
struct ActorLite {
    handle: String,
    display_name: String,
}

#[derive(Debug, Serialize, Clone)]
struct UserLite {
    handle: String,
    display_name: String,
}

#[derive(Debug, Serialize)]
struct UserView {
    id: String,
    handle: String,
    display_name: String,
    status: String,
    created_at: String,
    updated_at: String,
    metadata: Value,
}

#[derive(Debug, Serialize)]
struct IssueView {
    id: String,
    key: String,
    project: String,
    number: i64,
    title: String,
    body: String,
    status: String,
    priority: Option<String>,
    labels: Vec<String>,
    assignee: Option<UserLite>,
    reporter: Option<ActorLite>,
    external: Value,
    metadata: Value,
    created_at: String,
    updated_at: String,
    closed_at: Option<String>,
    archived_at: Option<String>,
}

#[derive(Debug, Serialize)]
struct CommentView {
    id: String,
    issue_key: String,
    author: ActorLite,
    body: String,
    created_at: String,
    updated_at: Option<String>,
    archived_at: Option<String>,
    metadata: Value,
    external: Value,
}

#[derive(Debug, Serialize)]
struct EventView {
    id: String,
    project: Option<String>,
    entity_type: String,
    entity_id: String,
    issue_key: Option<String>,
    actor: ActorLite,
    action: String,
    payload: Value,
    created_at: String,
    request_id: Option<String>,
    external: Value,
}

#[derive(Debug, Serialize)]
struct AlignmentReviewView {
    id: String,
    issue_key: String,
    status: String,
    summary: String,
    evidence: Value,
    notes: Value,
    decision: Option<String>,
    rationale: Option<String>,
    submitted_by: ActorLite,
    decided_by: Option<ActorLite>,
    submitted_at: String,
    updated_at: String,
    decided_at: Option<String>,
    metadata: Value,
}

#[derive(Debug, Serialize)]
struct ProjectView {
    id: String,
    key: String,
    name: String,
    status: String,
    next_issue_number: i64,
    created_at: String,
    updated_at: String,
    metadata: Value,
}

#[derive(Debug, Serialize)]
struct LabelView {
    id: String,
    name: String,
    color: Option<String>,
    description: Option<String>,
    created_at: String,
    updated_at: String,
    metadata: Value,
}

#[derive(Debug, Serialize)]
struct LinkView {
    id: String,
    source: String,
    target: String,
    link_type: String,
    created_at: String,
    created_by: ActorLite,
    metadata: Value,
}

#[derive(Debug, Deserialize)]
struct CreateIssueInput {
    project: Option<String>,
    title: String,
    #[serde(default)]
    body: String,
    priority: Option<String>,
    #[serde(default)]
    labels: Vec<String>,
    assignee: Option<String>,
    #[serde(default)]
    metadata: Value,
    #[serde(default)]
    external: Value,
}

#[derive(Debug, Deserialize)]
struct UpdateIssueInput {
    title: Option<String>,
    body: Option<String>,
    priority: Option<Option<String>>,
    assignee: Option<Option<String>>,
    #[serde(default)]
    metadata: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct StatusInput {
    status: String,
    reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AssignInput {
    assignee: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CommentInput {
    body: String,
    #[serde(default)]
    metadata: Value,
    #[serde(default)]
    external: Value,
}

#[derive(Debug, Deserialize)]
struct UpdateCommentInput {
    body: String,
}

#[derive(Debug, Deserialize)]
struct LabelInput {
    name: String,
    color: Option<String>,
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IssueLabelInput {
    label: String,
}

#[derive(Debug, Deserialize)]
struct LinkInput {
    target: String,
    link_type: String,
    #[serde(default)]
    metadata: Value,
}

#[derive(Debug, Deserialize)]
struct ExternalInput {
    #[serde(flatten)]
    external: Value,
}

#[derive(Debug, Deserialize)]
struct AlignmentSubmitInput {
    summary: String,
    #[serde(default)]
    evidence: Value,
    #[serde(default)]
    notes: Value,
    #[serde(default)]
    metadata: Value,
}

#[derive(Debug, Deserialize)]
struct AlignmentDecisionInput {
    decision: String,
    rationale: Option<String>,
    #[serde(default)]
    metadata: Value,
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    limit: Option<i64>,
    cursor: Option<String>,
    q: Option<String>,
    project: Option<String>,
    status: Option<String>,
    #[serde(default)]
    statuses: Vec<String>,
    label: Option<String>,
    #[serde(default)]
    labels: Vec<String>,
    assignee: Option<String>,
    reporter: Option<String>,
    priority: Option<String>,
    archived: Option<bool>,
    sort: Option<String>,
}

impl ListQuery {
    fn default_for_resource() -> Self {
        Self {
            limit: Some(50),
            cursor: None,
            q: None,
            project: None,
            status: None,
            statuses: Vec::new(),
            label: None,
            labels: Vec::new(),
            assignee: None,
            reporter: None,
            priority: None,
            archived: Some(false),
            sort: None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct CreateProjectInput {
    key: String,
    name: String,
    #[serde(default = "active_status")]
    status: String,
    #[serde(default)]
    metadata: Value,
}

#[derive(Debug, Deserialize)]
struct UpdateProjectInput {
    name: Option<String>,
    status: Option<String>,
    metadata: Option<Value>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, thiserror::Error)]
enum IssueTrackerError {
    #[error("{entity} not found: {key}")]
    NotFound { entity: String, key: String },
    #[error("unauthorized")]
    Unauthorized,
    #[error("missing required scope: {required}")]
    Forbidden { required: String },
    #[error("missing required scope: active actor")]
    ActorInactive { handle: String, status: String },
    #[error("{field}: {message}")]
    Validation { field: String, message: String },
    #[error("{message}")]
    Conflict { message: String },
    #[error("{message}")]
    Storage { message: String },
    #[error("{message}")]
    Config { message: String },
    #[error("{message}")]
    Import { message: String },
    #[error("{message}")]
    ExternalRef { message: String },
}

impl IntoResponse for IssueTrackerError {
    fn into_response(self) -> Response {
        let (status, code, details) = match &self {
            IssueTrackerError::Unauthorized => {
                (StatusCode::UNAUTHORIZED, "unauthorized", json!({}))
            }
            IssueTrackerError::Forbidden { required } => (
                StatusCode::FORBIDDEN,
                "forbidden",
                json!({"required": required}),
            ),
            IssueTrackerError::ActorInactive { handle, status } => (
                StatusCode::FORBIDDEN,
                "forbidden",
                json!({
                    "reason": "actor_inactive",
                    "required": "active actor",
                    "actor": {
                        "handle": handle,
                        "status": status
                    }
                }),
            ),
            IssueTrackerError::NotFound { .. } => (StatusCode::NOT_FOUND, "not_found", json!({})),
            IssueTrackerError::Validation { field, message } => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation",
                json!({"field": field, "message": message}),
            ),
            IssueTrackerError::Conflict { .. } => (StatusCode::CONFLICT, "conflict", json!({})),
            IssueTrackerError::Config { .. } => {
                (StatusCode::UNPROCESSABLE_ENTITY, "config", json!({}))
            }
            IssueTrackerError::Import { .. } => {
                (StatusCode::UNPROCESSABLE_ENTITY, "import", json!({}))
            }
            IssueTrackerError::ExternalRef { .. } => {
                (StatusCode::UNPROCESSABLE_ENTITY, "external_ref", json!({}))
            }
            IssueTrackerError::Storage { .. } => {
                (StatusCode::INTERNAL_SERVER_ERROR, "storage", json!({}))
            }
        };
        let message = self.to_string();
        (
            status,
            Json(json!({
                "error": {
                    "code": code,
                    "message": message,
                    "details": details
                }
            })),
        )
            .into_response()
    }
}

impl From<sqlx::Error> for IssueTrackerError {
    fn from(value: sqlx::Error) -> Self {
        Self::Storage {
            message: value.to_string(),
        }
    }
}

impl From<anyhow::Error> for IssueTrackerError {
    fn from(value: anyhow::Error) -> Self {
        let value = match value.downcast::<IssueTrackerError>() {
            Ok(err) => return err,
            Err(value) => value,
        };
        let message = value.to_string();
        if let Some(required) = message.strip_prefix("__forbidden__:") {
            return Self::Forbidden {
                required: required.to_string(),
            };
        }
        if let Some((entity, key)) = message.split_once(" not found: ") {
            return Self::NotFound {
                entity: entity.to_string(),
                key: key.to_string(),
            };
        }
        Self::Validation {
            field: "request".to_string(),
            message,
        }
    }
}

type HttpResult<T> = std::result::Result<Json<T>, IssueTrackerError>;

pub async fn run() -> Result<()> {
    let cli = Cli::parse();
    init_tracing();

    match &cli.command {
        Command::Init(args) => {
            let paths = workspace_paths(&cli, true)?;
            let output = init_workspace(&paths, args).await?;
            print_output(cli.json, &output)?;
        }
        Command::Serve(args) => {
            if is_external_bind(args.addr) && !args.require_token {
                return Err(anyhow!(
                    "external bind requires token authentication; use --require-token"
                ));
            }
            let state = load_state(&cli).await?;
            serve_http(state, args.addr).await?;
        }
        Command::Workspace { command } => {
            let state = load_state(&cli).await?;
            match command {
                WorkspaceCommand::Create(args) => {
                    let workspace = create_workspace(&state, args, None).await?;
                    print_output(cli.json, &workspace)?;
                }
                WorkspaceCommand::List => {
                    let workspaces = list_workspaces(&state.pool).await?;
                    print_output(
                        cli.json,
                        &Page {
                            items: workspaces,
                            next_cursor: None,
                        },
                    )?;
                }
                WorkspaceCommand::Show { workspace } => {
                    let workspace = get_workspace_view(&state.pool, workspace).await?;
                    print_output(cli.json, &workspace)?;
                }
            }
        }
        Command::User { command } => {
            let state = load_state(&cli).await?;
            match command {
                UserCommand::Create(args) => {
                    let user = create_user(&state, args, None).await?;
                    print_output(cli.json, &user)?;
                }
                UserCommand::List { target_workspace } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let users = list_users(&state.pool, &workspace_id).await?;
                    print_output(
                        cli.json,
                        &Page {
                            items: users,
                            next_cursor: None,
                        },
                    )?;
                }
                UserCommand::Show {
                    handle,
                    target_workspace,
                } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let user = get_user_view(&state.pool, &workspace_id, handle).await?;
                    print_output(cli.json, &user)?;
                }
                UserCommand::Disable {
                    handle,
                    target_workspace,
                } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let user = disable_user(&state, &workspace_id, handle, None).await?;
                    print_output(cli.json, &user)?;
                }
            }
        }
        Command::Config { command } => {
            let paths = workspace_paths(&cli, false)?;
            match command {
                ConfigCommand::Validate => {
                    let cfg = load_config(&paths.config)?;
                    let report = validate_config(&cfg);
                    print_output(cli.json, &report)?;
                    if !report["valid"].as_bool().unwrap_or(false) {
                        std::process::exit(1);
                    }
                }
                ConfigCommand::Apply {
                    target_workspace,
                    dry_run,
                } => {
                    let state = load_state(&cli).await?;
                    let cfg = load_config(&paths.config)?;
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let report = apply_config(&state, &cfg, *dry_run, &workspace_id).await?;
                    print_output(cli.json, &report)?;
                }
                ConfigCommand::Export => {
                    let cfg = load_config(&paths.config)?;
                    if cli.json {
                        print_output(true, &cfg)?;
                    } else {
                        println!("{}", toml::to_string_pretty(&cfg)?);
                    }
                }
            }
        }
        Command::Actor { command } => {
            let state = load_state(&cli).await?;
            match command {
                ActorCommand::Create(args) => {
                    let actor = create_actor(&state, args, None).await?;
                    print_output(cli.json, &actor)?;
                }
                ActorCommand::List { target_workspace } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let actors = list_actors(&state, &workspace_id).await?;
                    print_output(
                        cli.json,
                        &Page {
                            items: actors,
                            next_cursor: None,
                        },
                    )?;
                }
                ActorCommand::Show {
                    handle,
                    target_workspace,
                } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let actor =
                        get_actor_view_in_workspace(&state.pool, &workspace_id, handle).await?;
                    print_output(cli.json, &actor)?;
                }
                ActorCommand::Disable {
                    handle,
                    target_workspace,
                } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let actor = disable_actor_in_workspace(&state, &workspace_id, handle).await?;
                    print_output(cli.json, &actor)?;
                }
                ActorCommand::SetRole(args) => {
                    let membership = set_actor_role(&state, args, None).await?;
                    print_output(cli.json, &membership)?;
                }
            }
        }
        Command::Token { command } => {
            let state = load_state(&cli).await?;
            match command {
                TokenCommand::Create(args) => {
                    let token = create_token(&state, args, None).await?;
                    print_output(cli.json, &token)?;
                }
                TokenCommand::List { target_workspace } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let tokens = list_tokens_in_workspace(&state.pool, &workspace_id).await?;
                    print_output(
                        cli.json,
                        &Page {
                            items: tokens,
                            next_cursor: None,
                        },
                    )?;
                }
                TokenCommand::Revoke {
                    token_id,
                    target_workspace,
                } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let token = revoke_token_in_workspace(&state, token_id, &workspace_id).await?;
                    print_output(cli.json, &token)?;
                }
            }
        }
        Command::Db { command } => {
            let state = load_state(&cli).await?;
            match command {
                DbCommand::Status => {
                    let counts = db_status(&state.pool).await?;
                    print_output(cli.json, &counts)?;
                }
                DbCommand::Migrate => {
                    migrate(&state.pool).await?;
                    print_output(cli.json, &json!({"migrated": true}))?;
                }
            }
        }
        Command::Health => {
            let state = load_state(&cli).await?;
            sqlx::query("SELECT 1").execute(&state.pool).await?;
            print_output(cli.json, &json!({"ok": true}))?;
        }
        Command::Import { command } => {
            let state = load_state(&cli).await?;
            match command {
                ImportCommand::Preview { file } => {
                    let report = import_preview(file)?;
                    print_output(cli.json, &report)?;
                }
                ImportCommand::Run {
                    file,
                    target_workspace,
                } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let report = import_run(&state, file, &workspace_id).await?;
                    print_output(cli.json, &report)?;
                }
            }
        }
        Command::Export { command } => {
            let state = load_state(&cli).await?;
            match command {
                ExportCommand::Issuepack {
                    output,
                    target_workspace,
                } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let report = export_issuepack(&state, output, &workspace_id).await?;
                    print_output(cli.json, &report)?;
                }
                ExportCommand::Jsonl {
                    output,
                    target_workspace,
                } => {
                    let workspace_id =
                        resolve_required_workspace_arg(&state.pool, target_workspace.as_deref())
                            .await?;
                    let report = export_jsonl(&state, output, &workspace_id).await?;
                    print_output(cli.json, &report)?;
                }
            }
        }
        Command::Alignment { command } => {
            let state = load_state(&cli).await?;
            let system_ctx = system_auth_context(&state).await?;
            match command {
                AlignmentCommand::Get {
                    key,
                    target_workspace,
                } => {
                    let mut ctx = system_ctx
                        .with_workspace(&state, target_workspace.as_deref())
                        .await?;
                    ctx.scopes.insert("alignment:read".to_string());
                    let review = get_alignment_review(&state, &ctx, key).await?;
                    print_output(cli.json, &review)?;
                }
                AlignmentCommand::Submit(args) => {
                    let mut ctx = system_ctx
                        .with_workspace(&state, args.target_workspace.as_deref())
                        .await?;
                    ctx.scopes.insert("alignment:write".to_string());
                    let input = AlignmentSubmitInput {
                        summary: args.summary.clone(),
                        evidence: serde_json::from_str(&args.evidence)?,
                        notes: serde_json::from_str(&args.notes)?,
                        metadata: json!({}),
                    };
                    let review = submit_alignment_review(&state, &ctx, &args.key, input).await?;
                    print_output(cli.json, &review)?;
                }
                AlignmentCommand::Decide(args) => {
                    let mut ctx = system_ctx
                        .with_workspace(&state, args.target_workspace.as_deref())
                        .await?;
                    ctx.scopes.insert("alignment:write".to_string());
                    let input = AlignmentDecisionInput {
                        decision: args.decision.clone(),
                        rationale: args.rationale.clone(),
                        metadata: json!({}),
                    };
                    let review = decide_alignment_review(&state, &ctx, &args.key, input).await?;
                    print_output(cli.json, &review)?;
                }
            }
        }
    }

    Ok(())
}

fn init_tracing() {
    let filter =
        env::var("ISSUE_TRACKER_LOG").unwrap_or_else(|_| "warn,issue_tracker=info".to_string());
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new(filter))
        .with_target(false)
        .try_init();
}

fn active_status() -> String {
    "active".to_string()
}

fn print_output<T: Serialize>(_as_json: bool, value: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn workspace_paths(cli: &Cli, for_init: bool) -> Result<WorkspacePaths> {
    let root = if let Some(path) = &cli.state_dir {
        path.clone()
    } else if let Ok(path) = env::var("ISSUE_TRACKER_STATE_DIR") {
        PathBuf::from(path)
    } else if for_init {
        env::current_dir()?.join(".issue-tracker")
    } else {
        find_workspace(env::current_dir()?)?
    };
    let db = cli
        .db
        .clone()
        .unwrap_or_else(|| root.join("issue-tracker.sqlite"));
    Ok(WorkspacePaths {
        config: root.join("config.toml"),
        secret: root.join("secret"),
        db,
        root,
    })
}

fn find_workspace(mut dir: PathBuf) -> Result<PathBuf> {
    loop {
        let candidate = dir.join(".issue-tracker");
        if candidate.exists() {
            return Ok(candidate);
        }
        if !dir.pop() {
            return Err(anyhow!(
                "state directory not found; run issue-tracker init or pass --state-dir"
            ));
        }
    }
}

async fn load_state(cli: &Cli) -> Result<AppState> {
    let paths = workspace_paths(cli, false)?;
    let config = Arc::new(load_config(&paths.config)?);
    let secret = Arc::new(fs::read(&paths.secret).with_context(|| {
        format!(
            "failed to read workspace secret at {}",
            paths.secret.display()
        )
    })?);
    let pool = connect_db(&paths.db).await?;
    migrate(&pool).await?;
    Ok(AppState {
        pool,
        workspace: paths,
        config,
        secret,
        bind_addr: None,
    })
}

async fn init_workspace(paths: &WorkspacePaths, args: &InitArgs) -> Result<Value> {
    validate_project_key(&args.project)?;
    fs::create_dir_all(&paths.root)?;
    fs::create_dir_all(paths.root.join("exports"))?;
    fs::create_dir_all(paths.root.join("imports"))?;
    if !paths.secret.exists() {
        let mut secret = [0_u8; 32];
        rand::thread_rng().fill_bytes(&mut secret);
        fs::write(&paths.secret, URL_SAFE_NO_PAD.encode(secret))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&paths.secret, fs::Permissions::from_mode(0o600))?;
        }
    }
    if !paths.config.exists() {
        fs::write(&paths.config, default_config(args)?)?;
    }
    let cfg = load_config(&paths.config)?;
    let pool = connect_db(&paths.db).await?;
    migrate(&pool).await?;
    let now = now()?;
    let workspace_id = new_id();
    let project_id = new_id();
    let system_actor_id = new_id();
    let local_actor_id = new_id();
    let owner_membership_id = new_id();
    let system_membership_id = new_id();
    let snapshot_id = new_id();
    let local_handle = env::var("USER").unwrap_or_else(|_| "local".to_string());
    let config_toml = fs::read_to_string(&paths.config)?;
    let content_hash = digest_hex(config_toml.as_bytes());

    sqlx::query(
        r#"
        INSERT OR IGNORE INTO workspaces (workspace_id, name, default_project_id, created_at, updated_at, metadata_json)
        VALUES (?1, ?2, ?3, ?4, ?4, '{}')
        "#,
    )
    .bind(&workspace_id)
    .bind(&args.name)
    .bind(&project_id)
    .bind(&now)
    .execute(&pool)
    .await?;

    let workspace_id = get_workspace_id(&pool).await?;
    sqlx::query("INSERT OR IGNORE INTO projects (project_id, workspace_id, key, name, status, next_issue_number, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, 'active', 1, ?5, ?5, '{}')")
        .bind(&project_id)
        .bind(&workspace_id)
        .bind(&args.project)
        .bind(cfg.projects.get(&args.project).map(|p| p.name.as_str()).unwrap_or(&args.project))
        .bind(&now)
        .execute(&pool)
        .await?;
    let project_id = get_project_id(&pool, &args.project).await?;
    sqlx::query("UPDATE workspaces SET default_project_id = ?1, name = ?2, updated_at = ?3")
        .bind(&project_id)
        .bind(&args.name)
        .bind(&now)
        .execute(&pool)
        .await?;

    sqlx::query("INSERT OR IGNORE INTO actors (actor_id, workspace_id, user_id, kind, handle, display_name, status, created_at, updated_at, metadata_json) VALUES (?1, ?2, NULL, 'system', 'system', 'System', 'active', ?3, ?3, '{}')")
        .bind(&system_actor_id)
        .bind(&workspace_id)
        .bind(&now)
        .execute(&pool)
        .await?;
    let system_actor_id = get_actor_id(&pool, "system").await?;

    sqlx::query("INSERT OR IGNORE INTO users (user_id, workspace_id, handle, display_name, status, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?3, 'active', ?4, ?4, '{}')")
        .bind(&local_actor_id)
        .bind(&workspace_id)
        .bind(&local_handle)
        .bind(&now)
        .execute(&pool)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO actors (actor_id, workspace_id, user_id, kind, handle, display_name, status, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?1, 'human', ?3, ?3, 'active', ?4, ?4, '{}')")
        .bind(&local_actor_id)
        .bind(&workspace_id)
        .bind(&local_handle)
        .bind(&now)
        .execute(&pool)
        .await?;
    let local_actor_id = get_actor_id(&pool, &local_handle).await?;
    sqlx::query("INSERT OR IGNORE INTO memberships (membership_id, actor_id, workspace_id, project_id, role, created_at, created_by_actor_id, metadata_json) VALUES (?1, ?2, ?3, NULL, 'owner', ?4, ?5, '{}')")
        .bind(&owner_membership_id)
        .bind(&local_actor_id)
        .bind(&workspace_id)
        .bind(&now)
        .bind(&system_actor_id)
        .execute(&pool)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO memberships (membership_id, actor_id, workspace_id, project_id, role, created_at, created_by_actor_id, metadata_json) VALUES (?1, ?2, ?3, NULL, 'owner', ?4, ?2, '{}')")
        .bind(&system_membership_id)
        .bind(&system_actor_id)
        .bind(&workspace_id)
        .bind(&now)
        .execute(&pool)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO config_snapshots (config_snapshot_id, workspace_id, version, content_toml, content_hash, created_at, created_by_actor_id) VALUES (?1, ?2, 1, ?3, ?4, ?5, ?6)")
        .bind(&snapshot_id)
        .bind(&workspace_id)
        .bind(&config_toml)
        .bind(&content_hash)
        .bind(&now)
        .bind(&system_actor_id)
        .execute(&pool)
        .await?;

    sync_config_catalog(&pool, &cfg).await?;
    record_event_pool(
        &pool,
        &workspace_id,
        Some(&project_id),
        "project",
        &project_id,
        None,
        &system_actor_id,
        "project.created",
        json!({"key": args.project, "name": args.name}),
        None,
        None,
    )
    .await?;
    record_event_pool(
        &pool,
        &workspace_id,
        None,
        "config",
        &snapshot_id,
        None,
        &system_actor_id,
        "config.applied",
        json!({"version": 1}),
        None,
        None,
    )
    .await?;

    Ok(json!({
        "workspace": {"id": workspace_id, "name": args.name},
        "default_project": {"id": project_id, "key": args.project},
        "path": paths.root,
    }))
}

async fn create_workspace(
    state: &AppState,
    args: &WorkspaceCreateArgs,
    creator: Option<&AuthContext>,
) -> Result<WorkspaceView> {
    validate_project_key(&args.project)?;
    let cfg = state.config.as_ref();
    let workspace_id = new_id();
    let project_id = new_id();
    let system_actor_id = new_id();
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "INSERT INTO workspaces (workspace_id, name, default_project_id, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, ?4, '{}')",
    )
    .bind(&workspace_id)
    .bind(&args.name)
    .bind(&project_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO projects (project_id, workspace_id, key, name, status, next_issue_number, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, 'active', 1, ?5, ?5, '{}')")
        .bind(&project_id)
        .bind(&workspace_id)
        .bind(&args.project)
        .bind(cfg.projects.get(&args.project).map(|p| p.name.as_str()).unwrap_or(&args.project))
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO actors (actor_id, workspace_id, user_id, kind, handle, display_name, status, created_at, updated_at, metadata_json) VALUES (?1, ?2, NULL, 'system', 'system', 'System', 'active', ?3, ?3, '{}')")
        .bind(&system_actor_id)
        .bind(&workspace_id)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO memberships (membership_id, actor_id, workspace_id, project_id, role, created_at, created_by_actor_id, metadata_json) VALUES (?1, ?2, ?3, NULL, 'owner', ?4, ?2, '{}')")
        .bind(new_id())
        .bind(&system_actor_id)
        .bind(&workspace_id)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    if let Some(creator) = creator {
        sqlx::query("INSERT OR IGNORE INTO memberships (membership_id, actor_id, workspace_id, project_id, role, created_at, created_by_actor_id, metadata_json) VALUES (?1, ?2, ?3, NULL, 'owner', ?4, ?2, '{}')")
            .bind(new_id())
            .bind(&creator.actor_id)
            .bind(&workspace_id)
            .bind(&now)
            .execute(&mut *tx)
            .await?;
    }
    record_event_tx(
        &mut tx,
        &workspace_id,
        Some(&project_id),
        "project",
        &project_id,
        None,
        &system_actor_id,
        "project.created",
        json!({"key": args.project, "name": args.name}),
        None,
        None,
    )
    .await?;
    tx.commit().await?;
    get_workspace_view(&state.pool, &args.name).await
}

async fn list_workspaces(pool: &SqlitePool) -> Result<Vec<WorkspaceView>> {
    let rows = sqlx::query(
        "SELECT w.workspace_id, w.name, p.key default_project FROM workspaces w LEFT JOIN projects p ON p.project_id = w.default_project_id ORDER BY w.name ASC",
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter().map(workspace_from_row).collect()
}

async fn get_workspace_view(pool: &SqlitePool, workspace: &str) -> Result<WorkspaceView> {
    let row = sqlx::query(
        "SELECT w.workspace_id, w.name, p.key default_project FROM workspaces w LEFT JOIN projects p ON p.project_id = w.default_project_id WHERE w.workspace_id = ?1 OR w.name = ?1 LIMIT 1",
    )
    .bind(workspace)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("workspace not found: {workspace}"))?;
    workspace_from_row(row)
}

fn workspace_from_row(row: SqliteRow) -> Result<WorkspaceView> {
    Ok(WorkspaceView {
        id: row.try_get("workspace_id")?,
        name: row.try_get("name")?,
        default_project: row.try_get("default_project")?,
    })
}

fn default_config(args: &InitArgs) -> Result<String> {
    Ok(format!(
        r#"[workspace]
name = "{}"

[defaults]
project = "{}"
status = "open"
priority = "p2"

[projects.{}]
name = "{}"

[statuses.open]
order = 10
category = "open"
closed = false

[statuses.in_progress]
order = 20
category = "active"
closed = false

[statuses.blocked]
order = 30
category = "blocked"
closed = false

[statuses.done]
order = 40
category = "closed"
closed = true

[priorities.p0]
order = 0
label = "Urgent"

[priorities.p1]
order = 1
label = "High"

[priorities.p2]
order = 2
label = "Normal"

[priorities.p3]
order = 3
label = "Low"

[labels.bug]
color = "red"
description = "Incorrect behavior"

[labels.feature]
color = "blue"
description = "New capability"

[labels.needs_triage]
name = "needs-triage"
color = "yellow"
description = "Requires initial review"
"#,
        args.name, args.project, args.project, args.project
    ))
}

fn load_config(path: &Path) -> Result<ConfigFile> {
    let raw = fs::read_to_string(path)
        .with_context(|| format!("failed to read config at {}", path.display()))?;
    let config: ConfigFile = toml::from_str(&raw)?;
    let report = validate_config(&config);
    if !report["valid"].as_bool().unwrap_or(false) {
        return Err(anyhow!("invalid config: {}", report));
    }
    Ok(config)
}

fn validate_config(config: &ConfigFile) -> Value {
    let mut errors = Vec::new();
    if config.workspace.name.trim().is_empty() {
        errors.push(json!({"field": "workspace.name", "message": "required"}));
    }
    if validate_project_key(&config.defaults.project).is_err() {
        errors.push(json!({"field": "defaults.project", "message": "invalid project key"}));
    }
    if !config.projects.contains_key(&config.defaults.project) {
        errors.push(json!({"field": "defaults.project", "message": "project is not defined"}));
    }
    if !config.statuses.contains_key(&config.defaults.status) {
        errors.push(json!({"field": "defaults.status", "message": "status is not defined"}));
    }
    if let Some(priority) = &config.defaults.priority {
        if !config.priorities.contains_key(priority) {
            errors
                .push(json!({"field": "defaults.priority", "message": "priority is not defined"}));
        }
    }
    for key in config.projects.keys() {
        if validate_project_key(key).is_err() {
            errors.push(
                json!({"field": format!("projects.{key}"), "message": "invalid project key"}),
            );
        }
    }
    for (key, label) in &config.labels {
        let name = label.name.as_deref().unwrap_or(key);
        if validate_label_name(name).is_err() {
            errors.push(json!({
                "field": format!("labels.{key}.name"),
                "message": "label name must be lowercase kebab-case"
            }));
        }
    }
    json!({"valid": errors.is_empty(), "errors": errors})
}

async fn apply_config(
    state: &AppState,
    cfg: &ConfigFile,
    dry_run: bool,
    workspace_id: &str,
) -> Result<Value> {
    let report = validate_config(cfg);
    if !report["valid"].as_bool().unwrap_or(false) {
        return Ok(json!({"valid": false, "dry_run": dry_run, "errors": report["errors"].clone()}));
    }
    let plan = json!({
        "projects": cfg.projects.keys().collect::<Vec<_>>(),
        "statuses": cfg.statuses.keys().collect::<Vec<_>>(),
        "priorities": cfg.priorities.keys().collect::<Vec<_>>(),
        "labels": cfg.labels.keys().collect::<Vec<_>>()
    });
    if dry_run {
        return Ok(json!({"valid": true, "dry_run": true, "plan": plan, "applied": false}));
    }
    let actor_id = get_actor_id_in_workspace(&state.pool, workspace_id, "system").await?;
    let content = toml::to_string_pretty(cfg)?;
    let mut tx = state.pool.begin().await?;
    sync_config_catalog_tx(&mut tx, workspace_id, cfg).await?;
    let version: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(version), 0) + 1 FROM config_snapshots")
            .fetch_one(&mut *tx)
            .await?;
    sqlx::query("INSERT INTO config_snapshots (config_snapshot_id, workspace_id, version, content_toml, content_hash, created_at, created_by_actor_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")
        .bind(new_id())
        .bind(workspace_id)
        .bind(version)
        .bind(&content)
        .bind(digest_hex(content.as_bytes()))
        .bind(now()?)
        .bind(&actor_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        workspace_id,
        None,
        "config",
        workspace_id,
        None,
        &actor_id,
        "config.applied",
        json!({"version": version}),
        None,
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(json!({"valid": true, "dry_run": false, "plan": plan, "applied": true, "version": version}))
}

async fn sync_config_catalog(pool: &SqlitePool, cfg: &ConfigFile) -> Result<()> {
    let workspace_id = get_workspace_id(pool).await?;
    let mut tx = pool.begin().await?;
    sync_config_catalog_tx(&mut tx, &workspace_id, cfg).await?;
    tx.commit().await?;
    Ok(())
}

async fn sync_config_catalog_tx(
    tx: &mut Transaction<'_, sqlx::Sqlite>,
    workspace_id: &str,
    cfg: &ConfigFile,
) -> Result<()> {
    let now = now()?;
    for (key, project) in &cfg.projects {
        validate_project_key(key)?;
        sqlx::query("INSERT OR IGNORE INTO projects (project_id, workspace_id, key, name, status, next_issue_number, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, 'active', 1, ?5, ?5, '{}')")
            .bind(new_id())
            .bind(workspace_id)
            .bind(key)
            .bind(&project.name)
            .bind(&now)
            .execute(&mut **tx)
            .await?;
    }
    for (key, label) in &cfg.labels {
        let name = label.name.as_deref().unwrap_or(key);
        validate_label_name(name)?;
        sqlx::query("INSERT OR IGNORE INTO labels (label_id, workspace_id, name, color, description, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, '{}')")
            .bind(new_id())
            .bind(workspace_id)
            .bind(name)
            .bind(&label.color)
            .bind(&label.description)
            .bind(&now)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

async fn create_user(
    state: &AppState,
    args: &UserCreateArgs,
    ctx: Option<&AuthContext>,
) -> Result<UserView> {
    if let Some(ctx) = ctx {
        authorize(&state.pool, ctx, Action::ActorManage, None, None)
            .await
            .map_err(anyhow_from_tracker)?;
    }
    validate_actor_handle(&args.handle)?;
    let workspace_id = if let Some(ctx) = ctx {
        ctx.workspace_id.clone()
    } else {
        resolve_required_workspace_arg(&state.pool, args.target_workspace.as_deref()).await?
    };
    let user_id = new_id();
    let now = now()?;
    let creator = ctx
        .map(|c| c.actor_id.clone())
        .unwrap_or(get_actor_id_in_workspace(&state.pool, &workspace_id, "system").await?);
    let mut tx = state.pool.begin().await?;
    sqlx::query("INSERT INTO users (user_id, workspace_id, handle, display_name, status, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, 'active', ?5, ?5, '{}')")
        .bind(&user_id)
        .bind(&workspace_id)
        .bind(&args.handle)
        .bind(&args.display_name)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &workspace_id,
        None,
        "user",
        &user_id,
        None,
        &creator,
        "user.created",
        json!({"handle": args.handle}),
        ctx.map(|c| c.request_id.as_str()),
        None,
    )
    .await?;
    tx.commit().await?;
    get_user_view(&state.pool, &workspace_id, &args.handle).await
}

async fn list_users(pool: &SqlitePool, workspace_id: &str) -> Result<Vec<UserView>> {
    let rows = sqlx::query("SELECT * FROM users WHERE workspace_id = ?1 ORDER BY handle ASC")
        .bind(workspace_id)
        .fetch_all(pool)
        .await?;
    rows.into_iter().map(user_from_row).collect()
}

async fn get_user_view(pool: &SqlitePool, workspace_id: &str, handle: &str) -> Result<UserView> {
    let row = sqlx::query("SELECT * FROM users WHERE workspace_id = ?1 AND handle = ?2")
        .bind(workspace_id)
        .bind(handle)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("user not found: {handle}"))?;
    user_from_row(row)
}

async fn disable_user(
    state: &AppState,
    workspace_id: &str,
    handle: &str,
    ctx: Option<&AuthContext>,
) -> Result<UserView> {
    let user_id: String =
        sqlx::query_scalar("SELECT user_id FROM users WHERE workspace_id = ?1 AND handle = ?2")
            .bind(workspace_id)
            .bind(handle)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| anyhow!("user not found: {handle}"))?;
    let now = now()?;
    let actor_id = ctx
        .map(|c| c.actor_id.clone())
        .unwrap_or(get_actor_id_in_workspace(&state.pool, workspace_id, "system").await?);
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE users SET status = 'disabled', updated_at = ?1 WHERE user_id = ?2")
        .bind(&now)
        .bind(&user_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        workspace_id,
        None,
        "user",
        &user_id,
        None,
        &actor_id,
        "user.disabled",
        json!({"handle": handle}),
        ctx.map(|c| c.request_id.as_str()),
        None,
    )
    .await?;
    tx.commit().await?;
    get_user_view(&state.pool, workspace_id, handle).await
}

fn user_from_row(row: SqliteRow) -> Result<UserView> {
    Ok(UserView {
        id: row.try_get("user_id")?,
        handle: row.try_get("handle")?,
        display_name: row.try_get("display_name")?,
        status: row.try_get("status")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        metadata: parse_json(row.try_get::<String, _>("metadata_json")?)?,
    })
}

async fn create_actor(
    state: &AppState,
    args: &ActorCreateArgs,
    ctx: Option<&AuthContext>,
) -> Result<ActorView> {
    if let Some(ctx) = ctx {
        authorize(&state.pool, ctx, Action::ActorManage, None, None)
            .await
            .map_err(anyhow_from_tracker)?;
    }
    validate_actor_handle(&args.handle)?;
    let workspace_id = if let Some(ctx) = ctx {
        ctx.workspace_id.clone()
    } else {
        resolve_required_workspace_arg(&state.pool, args.target_workspace.as_deref()).await?
    };
    let actor_id = new_id();
    let now = now()?;
    let creator = ctx
        .map(|c| c.actor_id.clone())
        .unwrap_or(get_actor_id_in_workspace(&state.pool, &workspace_id, "system").await?);
    let user_handle = args.user.as_deref().or(match args.kind {
        ActorKind::Human | ActorKind::Agent => Some(args.handle.as_str()),
        ActorKind::Service | ActorKind::System => None,
    });
    let mut tx = state.pool.begin().await?;
    let user_id = if let Some(user_handle) = user_handle {
        sqlx::query("INSERT OR IGNORE INTO users (user_id, workspace_id, handle, display_name, status, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, 'active', ?5, ?5, '{}')")
            .bind(new_id())
            .bind(&workspace_id)
            .bind(user_handle)
            .bind(&args.display_name)
            .bind(&now)
            .execute(&mut *tx)
            .await?;
        Some(
            sqlx::query_scalar::<_, String>(
                "SELECT user_id FROM users WHERE workspace_id = ?1 AND handle = ?2",
            )
            .bind(&workspace_id)
            .bind(user_handle)
            .fetch_one(&mut *tx)
            .await?,
        )
    } else {
        None
    };
    sqlx::query("INSERT INTO actors (actor_id, workspace_id, user_id, kind, handle, display_name, status, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'active', ?7, ?7, '{}')")
        .bind(&actor_id)
        .bind(&workspace_id)
        .bind(&user_id)
        .bind(args.kind.to_string())
        .bind(&args.handle)
        .bind(&args.display_name)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    let role = "member";
    sqlx::query("INSERT OR IGNORE INTO memberships (membership_id, actor_id, workspace_id, project_id, role, created_at, created_by_actor_id, metadata_json) VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, '{}')")
        .bind(new_id())
        .bind(&actor_id)
        .bind(&workspace_id)
        .bind(role)
        .bind(&now)
        .bind(&creator)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &workspace_id,
        None,
        "actor",
        &actor_id,
        None,
        &creator,
        "actor.created",
        json!({"handle": args.handle, "kind": args.kind.to_string()}),
        ctx.map(|c| c.request_id.as_str()),
        None,
    )
    .await?;
    tx.commit().await?;
    get_actor_view_in_workspace(&state.pool, &workspace_id, &args.handle).await
}

async fn list_actors(state: &AppState, workspace_id: &str) -> Result<Vec<ActorView>> {
    let rows = sqlx::query(
        "SELECT a.*, u.handle user_handle, u.display_name user_display_name FROM actors a LEFT JOIN users u ON u.user_id = a.user_id WHERE a.workspace_id = ?1 ORDER BY a.handle ASC",
    )
        .bind(workspace_id)
        .fetch_all(&state.pool)
        .await?;
    rows.into_iter().map(actor_from_row).collect()
}

async fn get_actor_view(pool: &SqlitePool, handle: &str) -> Result<ActorView> {
    let row = sqlx::query(
        "SELECT a.*, u.handle user_handle, u.display_name user_display_name FROM actors a LEFT JOIN users u ON u.user_id = a.user_id WHERE a.handle = ?1 LIMIT 1",
    )
        .bind(handle)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("actor not found: {handle}"))?;
    actor_from_row(row)
}

async fn get_actor_view_in_workspace(
    pool: &SqlitePool,
    workspace_id: &str,
    handle: &str,
) -> Result<ActorView> {
    let row = sqlx::query(
        "SELECT a.*, u.handle user_handle, u.display_name user_display_name FROM actors a LEFT JOIN users u ON u.user_id = a.user_id WHERE a.workspace_id = ?1 AND a.handle = ?2",
    )
    .bind(workspace_id)
    .bind(handle)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("actor not found: {handle}"))?;
    actor_from_row(row)
}

async fn disable_actor_in_workspace(
    state: &AppState,
    workspace_id: &str,
    handle: &str,
) -> Result<ActorView> {
    let actor_id = get_actor_id_in_workspace(&state.pool, workspace_id, handle).await?;
    let now = now()?;
    let system_id = get_actor_id_in_workspace(&state.pool, workspace_id, "system").await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE actors SET status = 'disabled', updated_at = ?1 WHERE actor_id = ?2")
        .bind(&now)
        .bind(&actor_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE users SET status = 'disabled', updated_at = ?1 WHERE user_id = (SELECT user_id FROM actors WHERE actor_id = ?2)")
        .bind(&now)
        .bind(&actor_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        workspace_id,
        None,
        "actor",
        &actor_id,
        None,
        &system_id,
        "actor.disabled",
        json!({"handle": handle}),
        None,
        None,
    )
    .await?;
    tx.commit().await?;
    get_actor_view_in_workspace(&state.pool, workspace_id, handle).await
}

async fn set_actor_role(
    state: &AppState,
    args: &ActorRoleArgs,
    ctx: Option<&AuthContext>,
) -> Result<Value> {
    if let Some(ctx) = ctx {
        authorize(&state.pool, ctx, Action::ActorManage, None, None)
            .await
            .map_err(anyhow_from_tracker)?;
    }
    validate_role(&args.role)?;
    let workspace_id = if let Some(ctx) = ctx {
        ctx.workspace_id.clone()
    } else {
        resolve_required_workspace_arg(&state.pool, args.target_workspace.as_deref()).await?
    };
    let actor_id = get_actor_id_in_workspace(&state.pool, &workspace_id, &args.handle).await?;
    let project_id = if let Some(project) = &args.project {
        Some(get_project_id_in_workspace(&state.pool, &workspace_id, project).await?)
    } else {
        None
    };
    let creator = ctx
        .map(|c| c.actor_id.clone())
        .unwrap_or(get_actor_id_in_workspace(&state.pool, &workspace_id, "system").await?);
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    let existing: Option<String> = if let Some(project_id) = &project_id {
        sqlx::query_scalar(
            "SELECT membership_id FROM memberships WHERE actor_id = ?1 AND workspace_id = ?2 AND project_id = ?3",
        )
        .bind(&actor_id)
        .bind(&workspace_id)
        .bind(project_id)
        .fetch_optional(&mut *tx)
        .await?
    } else {
        sqlx::query_scalar(
            "SELECT membership_id FROM memberships WHERE actor_id = ?1 AND workspace_id = ?2 AND project_id IS NULL",
        )
        .bind(&actor_id)
        .bind(&workspace_id)
        .fetch_optional(&mut *tx)
        .await?
    };
    let (membership_id, action) = if let Some(membership_id) = existing {
        sqlx::query("UPDATE memberships SET role = ?1, metadata_json = metadata_json WHERE membership_id = ?2")
            .bind(&args.role)
            .bind(&membership_id)
            .execute(&mut *tx)
            .await?;
        (membership_id, "membership.updated")
    } else {
        let membership_id = new_id();
        sqlx::query("INSERT INTO memberships (membership_id, actor_id, workspace_id, project_id, role, created_at, created_by_actor_id, metadata_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, '{}')")
            .bind(&membership_id)
            .bind(&actor_id)
            .bind(&workspace_id)
            .bind(&project_id)
            .bind(&args.role)
            .bind(&now)
            .bind(&creator)
            .execute(&mut *tx)
            .await?;
        (membership_id, "membership.created")
    };
    record_event_tx(
        &mut tx,
        &workspace_id,
        project_id.as_deref(),
        "membership",
        &membership_id,
        None,
        &creator,
        action,
        json!({"actor": args.handle, "role": args.role, "project": args.project}),
        ctx.map(|c| c.request_id.as_str()),
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(json!({
        "id": membership_id,
        "actor": args.handle,
        "role": args.role,
        "project": args.project,
    }))
}

fn actor_from_row(row: SqliteRow) -> Result<ActorView> {
    Ok(ActorView {
        id: row.try_get("actor_id")?,
        kind: row.try_get("kind")?,
        handle: row.try_get("handle")?,
        display_name: row.try_get("display_name")?,
        user: optional_user(
            row.try_get("user_handle")?,
            row.try_get("user_display_name")?,
        ),
        status: row.try_get("status")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        metadata: parse_json(row.try_get::<String, _>("metadata_json")?)?,
    })
}

async fn create_token(
    state: &AppState,
    args: &TokenCreateArgs,
    issuer: Option<&AuthContext>,
) -> Result<CreatedToken> {
    if args.scopes.is_empty() {
        return Err(anyhow!("at least one --scope is required"));
    }
    for scope in &args.scopes {
        validate_scope(scope)?;
    }
    let actor_handle = args
        .actor
        .as_deref()
        .or_else(|| issuer.map(|ctx| ctx.actor_handle.as_str()))
        .ok_or_else(|| anyhow!("--actor is required"))?;
    let workspace_id = if let Some(ctx) = issuer {
        ctx.workspace_id.clone()
    } else {
        resolve_required_workspace_arg(&state.pool, args.target_workspace.as_deref()).await?
    };
    if let Some(ctx) = issuer {
        authorize_token_create(state, ctx, actor_handle, args).await?;
    }
    let actor_row =
        sqlx::query("SELECT actor_id, handle, display_name, status FROM actors WHERE workspace_id = ?1 AND handle = ?2")
            .bind(&workspace_id)
            .bind(actor_handle)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| anyhow!("actor not found: {actor_handle}"))?;
    let status: String = actor_row.try_get("status")?;
    if status != "active" {
        return Err(anyhow!("actor is disabled: {actor_handle}"));
    }
    for project in &args.projects {
        validate_project_key(project)?;
        get_project_id_in_workspace(&state.pool, &workspace_id, project).await?;
    }
    let actor_id: String = actor_row.try_get("actor_id")?;
    let actor = ActorLite {
        handle: actor_row.try_get("handle")?,
        display_name: actor_row.try_get("display_name")?,
    };
    let token_id = new_id();
    let raw = new_token();
    let hash = token_hash(&state.secret, &raw)?;
    let now = now()?;
    let expires_at = parse_expires(args.expires_in.as_deref())?;
    let system_id = get_actor_id_in_workspace(&state.pool, &workspace_id, "system").await?;
    let event_actor_id = issuer
        .map(|ctx| ctx.actor_id.clone())
        .unwrap_or(system_id.clone());
    let request_id = issuer.map(|ctx| ctx.request_id.as_str());
    let mut tx = state.pool.begin().await?;
    sqlx::query("INSERT INTO tokens (token_id, actor_id, name, token_hash, scopes_json, project_allowlist_json, created_at, expires_at, metadata_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, '{}')")
        .bind(&token_id)
        .bind(&actor_id)
        .bind(&args.name)
        .bind(&hash)
        .bind(serde_json::to_string(&args.scopes)?)
        .bind(serde_json::to_string(&args.projects)?)
        .bind(&now)
        .bind(&expires_at)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &workspace_id,
        None,
        "token",
        &token_id,
        None,
        &event_actor_id,
        "token.created",
        json!({"actor": actor_handle, "scopes": args.scopes, "projects": args.projects}),
        request_id,
        None,
    )
    .await?;
    tx.commit().await?;
    let summary = get_token_summary(&state.pool, &token_id).await?;
    Ok(CreatedToken {
        token: raw,
        token_summary: summary,
        actor,
    })
}

async fn authorize_token_create(
    state: &AppState,
    ctx: &AuthContext,
    actor_handle: &str,
    args: &TokenCreateArgs,
) -> Result<()> {
    authorize(&state.pool, ctx, Action::TokenManage, None, None)
        .await
        .map_err(anyhow_from_tracker)?;
    if actor_handle != ctx.actor_handle {
        return Err(anyhow_from_tracker(IssueTrackerError::Forbidden {
            required: "own token subject".to_string(),
        }));
    }
    if actor_handle == "system" {
        return Err(anyhow_from_tracker(IssueTrackerError::Forbidden {
            required: "system tokens are CLI-only".to_string(),
        }));
    }
    for scope in &args.scopes {
        ensure_scope(ctx, scope).map_err(anyhow_from_tracker)?;
        ensure_role_allows_scope(&state.pool, ctx, scope).await?;
    }
    if !ctx.project_allowlist.is_empty() {
        if args.projects.is_empty() {
            return Err(anyhow_from_tracker(IssueTrackerError::Forbidden {
                required: "project allowlist cannot exceed issuer allowlist".to_string(),
            }));
        }
        for project in &args.projects {
            ensure_project_allowed(ctx, project).map_err(anyhow_from_tracker)?;
        }
    }
    Ok(())
}

async fn ensure_role_allows_scope(pool: &SqlitePool, ctx: &AuthContext, scope: &str) -> Result<()> {
    if scope == "admin:all" {
        let role = effective_role(pool, ctx, None).await?;
        if role.as_deref() == Some("owner") {
            return Ok(());
        }
        return Err(anyhow_from_tracker(IssueTrackerError::Forbidden {
            required: "owner role for admin:all".to_string(),
        }));
    }
    let Some(action) = action_for_scope(scope) else {
        return Err(anyhow!("invalid scope: {scope}"));
    };
    authorize(pool, ctx, action, None, None)
        .await
        .map_err(anyhow_from_tracker)
}

fn action_for_scope(scope: &str) -> Option<Action> {
    Some(match scope {
        "issue:read" | "label:read" | "project:read" => Action::IssueRead,
        "issue:create" => Action::IssueCreate,
        "issue:update" => Action::IssueUpdate,
        "issue:comment" => Action::IssueComment,
        "issue:status" => Action::IssueStatus,
        "issue:assign" => Action::IssueAssign,
        "issue:link" => Action::IssueLink,
        "issue:archive" => Action::IssueArchive,
        "label:manage" => Action::LabelManage,
        "project:manage" => Action::ProjectManage,
        "config:read" | "config:write" => Action::ConfigWrite,
        "actor:read" | "actor:manage" => Action::ActorManage,
        "token:manage" => Action::TokenManage,
        "import:run" => Action::ImportRun,
        "export:run" => Action::ExportRun,
        "event:read" => Action::EventRead,
        "external:write" => Action::ExternalWrite,
        "alignment:read" => Action::AlignmentRead,
        "alignment:write" => Action::AlignmentWrite,
        _ => return None,
    })
}

async fn list_tokens_in_workspace(
    pool: &SqlitePool,
    workspace_id: &str,
) -> Result<Vec<TokenSummary>> {
    let rows = sqlx::query(
        "SELECT t.token_id FROM tokens t JOIN actors a ON a.actor_id = t.actor_id WHERE a.workspace_id = ?1 ORDER BY t.created_at DESC",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::new();
    for row in rows {
        let token_id: String = row.try_get("token_id")?;
        out.push(get_token_summary(pool, &token_id).await?);
    }
    Ok(out)
}

async fn list_tokens_for_http(state: &AppState, ctx: &AuthContext) -> Result<Vec<TokenSummary>> {
    authorize(&state.pool, ctx, Action::TokenManage, None, None)
        .await
        .map_err(anyhow_from_tracker)?;
    let rows = if can_manage_all_tokens(&state.pool, ctx).await? {
        sqlx::query("SELECT t.token_id FROM tokens t JOIN actors a ON a.actor_id = t.actor_id WHERE a.workspace_id = ?1 ORDER BY t.created_at DESC")
            .bind(&ctx.workspace_id)
            .fetch_all(&state.pool)
            .await?
    } else {
        sqlx::query("SELECT token_id FROM tokens WHERE actor_id = ?1 ORDER BY created_at DESC")
            .bind(&ctx.actor_id)
            .fetch_all(&state.pool)
            .await?
    };
    let mut out = Vec::new();
    for row in rows {
        let token_id: String = row.try_get("token_id")?;
        out.push(get_token_summary(&state.pool, &token_id).await?);
    }
    Ok(out)
}

async fn can_manage_all_tokens(pool: &SqlitePool, ctx: &AuthContext) -> Result<bool> {
    Ok(effective_role(pool, ctx, None).await?.as_deref() == Some("owner"))
}

async fn revoke_token(
    state: &AppState,
    token_id: &str,
    issuer: Option<&AuthContext>,
) -> Result<TokenSummary> {
    if let Some(ctx) = issuer {
        authorize(&state.pool, ctx, Action::TokenManage, None, None)
            .await
            .map_err(anyhow_from_tracker)?;
        if !can_manage_all_tokens(&state.pool, ctx).await? {
            let owner_actor_id: String =
                sqlx::query_scalar("SELECT actor_id FROM tokens WHERE token_id = ?1")
                    .bind(token_id)
                    .fetch_optional(&state.pool)
                    .await?
                    .ok_or_else(|| anyhow!("token not found: {token_id}"))?;
            if owner_actor_id != ctx.actor_id {
                return Err(anyhow_from_tracker(IssueTrackerError::Forbidden {
                    required: "own token".to_string(),
                }));
            }
        }
    }
    let now = now()?;
    let workspace_id = if let Some(ctx) = issuer {
        ctx.workspace_id.clone()
    } else {
        resolve_token_workspace(&state.pool, token_id).await?
    };
    let system_id = get_actor_id_in_workspace(&state.pool, &workspace_id, "system").await?;
    let event_actor_id = issuer
        .map(|ctx| ctx.actor_id.clone())
        .unwrap_or(system_id.clone());
    let request_id = issuer.map(|ctx| ctx.request_id.as_str());
    let mut tx = state.pool.begin().await?;
    let result = sqlx::query("UPDATE tokens SET revoked_at = ?1 WHERE token_id = ?2")
        .bind(&now)
        .bind(token_id)
        .execute(&mut *tx)
        .await?;
    if result.rows_affected() == 0 {
        return Err(anyhow!("token not found: {token_id}"));
    }
    record_event_tx(
        &mut tx,
        &workspace_id,
        None,
        "token",
        token_id,
        None,
        &event_actor_id,
        "token.revoked",
        json!({"token_id": token_id}),
        request_id,
        None,
    )
    .await?;
    tx.commit().await?;
    get_token_summary(&state.pool, token_id).await
}

async fn revoke_token_in_workspace(
    state: &AppState,
    token_id: &str,
    workspace_id: &str,
) -> Result<TokenSummary> {
    let token_workspace_id = resolve_token_workspace(&state.pool, token_id).await?;
    if token_workspace_id != workspace_id {
        return Err(anyhow!("token not found in workspace: {token_id}"));
    }
    revoke_token(state, token_id, None).await
}

async fn get_token_summary(pool: &SqlitePool, token_id: &str) -> Result<TokenSummary> {
    let row = sqlx::query(
        "SELECT t.*, a.handle, a.display_name FROM tokens t JOIN actors a ON a.actor_id = t.actor_id WHERE t.token_id = ?1",
    )
    .bind(token_id)
    .fetch_one(pool)
    .await?;
    Ok(TokenSummary {
        id: row.try_get("token_id")?,
        actor: ActorLite {
            handle: row.try_get("handle")?,
            display_name: row.try_get("display_name")?,
        },
        name: row.try_get("name")?,
        scopes: parse_json(row.try_get::<String, _>("scopes_json")?)?,
        project_allowlist: parse_json(row.try_get::<String, _>("project_allowlist_json")?)?,
        created_at: row.try_get("created_at")?,
        expires_at: row.try_get("expires_at")?,
        last_used_at: row.try_get("last_used_at")?,
        revoked_at: row.try_get("revoked_at")?,
    })
}

async fn current_identity_view(state: &AppState, ctx: &AuthContext) -> Result<CurrentIdentityView> {
    let token_id = ctx
        .token_id
        .as_deref()
        .ok_or_else(|| anyhow!("current token identity is required"))?;
    let row = sqlx::query(
        r#"
        SELECT
          a.actor_id,
          a.handle,
          a.display_name,
          a.kind,
          a.status,
          t.token_id,
          t.name token_name,
          t.scopes_json,
          t.project_allowlist_json,
          t.expires_at,
          t.revoked_at,
          t.last_used_at,
          p.key default_project
        FROM tokens t
        JOIN actors a ON a.actor_id = t.actor_id
        JOIN workspaces w ON w.workspace_id = ?2
        LEFT JOIN projects p ON p.project_id = w.default_project_id
        WHERE t.token_id = ?1
        "#,
    )
    .bind(token_id)
    .bind(&ctx.workspace_id)
    .fetch_one(&state.pool)
    .await?;
    Ok(CurrentIdentityView {
        actor: CurrentActorView {
            id: row.try_get("actor_id")?,
            handle: row.try_get("handle")?,
            display_name: row.try_get("display_name")?,
            kind: row.try_get("kind")?,
            status: row.try_get("status")?,
        },
        token: CurrentTokenView {
            id: row.try_get("token_id")?,
            name: row.try_get("token_name")?,
            scopes: parse_json(row.try_get::<String, _>("scopes_json")?)?,
            project_allowlist: parse_json(row.try_get::<String, _>("project_allowlist_json")?)?,
            expires_at: row.try_get("expires_at")?,
            revoked_at: row.try_get("revoked_at")?,
            last_used_at: row.try_get("last_used_at")?,
        },
        workspace: CurrentWorkspaceView {
            id: ctx.workspace_id.clone(),
            name: ctx.workspace_name.clone(),
            default_project: row.try_get("default_project")?,
        },
    })
}

async fn system_auth_context(state: &AppState) -> Result<AuthContext> {
    let workspace_id = get_workspace_id(&state.pool).await?;
    let workspace_name = get_workspace_name(&state.pool, &workspace_id).await?;
    let actor_id = get_actor_id_in_workspace(&state.pool, &workspace_id, "system").await?;
    Ok(AuthContext {
        request_id: new_id(),
        actor_id,
        actor_handle: "system".to_string(),
        actor_kind: ActorKind::System,
        workspace_id,
        workspace_name,
        token_id: None,
        scopes: HashSet::from(["admin:all".to_string()]),
        project_allowlist: HashSet::new(),
        external: json!({}),
    })
}

async fn require_auth(
    state: &AppState,
    headers: &HeaderMap,
    required_scope: &str,
) -> std::result::Result<AuthContext, IssueTrackerError> {
    let ctx = require_auth_any(state, headers).await?;
    ensure_scope(&ctx, required_scope)?;
    Ok(ctx)
}

async fn require_auth_in_workspace(
    state: &AppState,
    headers: &HeaderMap,
    required_scope: &str,
    workspace: &str,
) -> std::result::Result<AuthContext, IssueTrackerError> {
    let ctx = require_auth_any_with_workspace(state, headers, Some(workspace)).await?;
    ensure_scope(&ctx, required_scope)?;
    Ok(ctx)
}

async fn require_auth_any(
    state: &AppState,
    headers: &HeaderMap,
) -> std::result::Result<AuthContext, IssueTrackerError> {
    require_auth_any_with_workspace(state, headers, None).await
}

async fn require_auth_any_with_workspace(
    state: &AppState,
    headers: &HeaderMap,
    requested_workspace: Option<&str>,
) -> std::result::Result<AuthContext, IssueTrackerError> {
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or(IssueTrackerError::Unauthorized)?;
    let token = auth
        .strip_prefix("Bearer ")
        .ok_or(IssueTrackerError::Unauthorized)?;
    let ctx = resolve_token(state, token, requested_workspace).await?;
    tracing::debug!(
        request.id = %ctx.request_id,
        actor.handle = %ctx.actor_handle,
        actor.kind = %ctx.actor_kind,
        token.id = ?ctx.token_id,
        external = %ctx.external,
        "authorized request"
    );
    Ok(ctx)
}

async fn resolve_token(
    state: &AppState,
    raw: &str,
    requested_workspace: Option<&str>,
) -> std::result::Result<AuthContext, IssueTrackerError> {
    let hash = token_hash(&state.secret, raw).map_err(|_| IssueTrackerError::Unauthorized)?;
    let row = sqlx::query(
        "SELECT t.token_id, t.scopes_json, t.project_allowlist_json, t.expires_at, t.revoked_at, a.actor_id, a.workspace_id actor_workspace_id, a.kind, a.handle, a.status FROM tokens t JOIN actors a ON a.actor_id = t.actor_id WHERE t.token_hash = ?1",
    )
    .bind(&hash)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(IssueTrackerError::Unauthorized)?;
    let actor_status: String = row.try_get("status")?;
    if actor_status != "active" {
        return Err(IssueTrackerError::ActorInactive {
            handle: row.try_get("handle")?,
            status: actor_status,
        });
    }
    let revoked_at: Option<String> = row.try_get("revoked_at")?;
    if revoked_at.is_some() {
        return Err(IssueTrackerError::Unauthorized);
    }
    let expires_at: Option<String> = row.try_get("expires_at")?;
    if let Some(expires_at) = expires_at {
        let expires = OffsetDateTime::parse(&expires_at, &Rfc3339)
            .map_err(|_| IssueTrackerError::Unauthorized)?;
        if expires < OffsetDateTime::now_utc() {
            return Err(IssueTrackerError::Unauthorized);
        }
    }
    let token_id: String = row.try_get("token_id")?;
    sqlx::query("UPDATE tokens SET last_used_at = ?1 WHERE token_id = ?2")
        .bind(now().map_err(|err| IssueTrackerError::Storage {
            message: err.to_string(),
        })?)
        .bind(&token_id)
        .execute(&state.pool)
        .await?;
    let kind: String = row.try_get("kind")?;
    let actor_workspace_id: String = row.try_get("actor_workspace_id")?;
    let workspace_id = if let Some(workspace) = requested_workspace {
        get_workspace_id_by_name_or_id(&state.pool, workspace)
            .await
            .map_err(|_| IssueTrackerError::NotFound {
                entity: "workspace".to_string(),
                key: workspace.to_string(),
            })?
    } else {
        actor_workspace_id
    };
    let workspace_name = get_workspace_name(&state.pool, &workspace_id)
        .await
        .map_err(|err| IssueTrackerError::Storage {
            message: err.to_string(),
        })?;
    Ok(AuthContext {
        request_id: new_id(),
        actor_id: row.try_get("actor_id")?,
        actor_handle: row.try_get("handle")?,
        actor_kind: <ActorKind as FromStr>::from_str(&kind).map_err(|err| {
            IssueTrackerError::Storage {
                message: err.to_string(),
            }
        })?,
        workspace_id,
        workspace_name,
        token_id: Some(token_id),
        scopes: parse_json::<Vec<String>>(row.try_get("scopes_json")?)
            .map_err(|err| IssueTrackerError::Storage {
                message: err.to_string(),
            })?
            .into_iter()
            .collect(),
        project_allowlist: parse_json::<Vec<String>>(row.try_get("project_allowlist_json")?)
            .map_err(|err| IssueTrackerError::Storage {
                message: err.to_string(),
            })?
            .into_iter()
            .collect(),
        external: json!({}),
    })
}

fn ensure_scope(ctx: &AuthContext, required: &str) -> std::result::Result<(), IssueTrackerError> {
    if ctx.scopes.contains("admin:all") || ctx.scopes.contains(required) {
        return Ok(());
    }
    if required == "label:read" && ctx.scopes.contains("issue:read") {
        return Ok(());
    }
    if required == "project:read" && ctx.scopes.contains("issue:read") {
        return Ok(());
    }
    Err(IssueTrackerError::Forbidden {
        required: required.to_string(),
    })
}

fn ensure_project_allowed(
    ctx: &AuthContext,
    project_key: &str,
) -> std::result::Result<(), IssueTrackerError> {
    if ctx.project_allowlist.is_empty() || ctx.project_allowlist.contains(project_key) {
        Ok(())
    } else {
        Err(IssueTrackerError::Forbidden {
            required: format!("project:{project_key}"),
        })
    }
}

async fn authorize(
    pool: &SqlitePool,
    ctx: &AuthContext,
    action: Action,
    project_id: Option<&str>,
    project_key: Option<&str>,
) -> std::result::Result<(), IssueTrackerError> {
    ensure_scope(ctx, action.scope())?;
    if let Some(project_key) = project_key {
        ensure_project_allowed(ctx, project_key)?;
    }
    if matches!(
        (ctx.actor_kind, action),
        (
            ActorKind::Agent,
            Action::ActorManage | Action::ConfigWrite | Action::ProjectManage
        )
    ) {
        return Err(IssueTrackerError::Forbidden {
            required: format!("agent policy denies {}", action.scope()),
        });
    }
    let role = effective_role(pool, ctx, project_id).await?;
    if role_allows(role.as_deref(), action) {
        Ok(())
    } else {
        Err(IssueTrackerError::Forbidden {
            required: format!("role for {}", action.scope()),
        })
    }
}

async fn effective_role(
    pool: &SqlitePool,
    ctx: &AuthContext,
    project_id: Option<&str>,
) -> std::result::Result<Option<String>, IssueTrackerError> {
    if let Some(project_id) = project_id {
        if let Some(role) = sqlx::query_scalar::<_, String>(
            "SELECT role FROM memberships WHERE actor_id = ?1 AND project_id = ?2",
        )
        .bind(&ctx.actor_id)
        .bind(project_id)
        .fetch_optional(pool)
        .await?
        {
            return Ok(Some(role));
        }
    }
    Ok(sqlx::query_scalar::<_, String>(
        "SELECT role FROM memberships WHERE actor_id = ?1 AND workspace_id = ?2 AND project_id IS NULL",
    )
    .bind(&ctx.actor_id)
    .bind(&ctx.workspace_id)
    .fetch_optional(pool)
    .await?)
}

fn role_allows(role: Option<&str>, action: Action) -> bool {
    let Some(role) = role else {
        return false;
    };
    if role == "owner" {
        return true;
    }
    match role {
        "admin" => !matches!(action, Action::ActorManage),
        "member" => matches!(
            action,
            Action::IssueRead
                | Action::IssueCreate
                | Action::IssueUpdate
                | Action::IssueComment
                | Action::IssueStatus
                | Action::IssueAssign
                | Action::IssueLink
                | Action::TokenManage
                | Action::ExportRun
                | Action::EventRead
                | Action::ExternalWrite
                | Action::AlignmentRead
                | Action::AlignmentWrite
        ),
        "viewer" => matches!(
            action,
            Action::IssueRead | Action::ExportRun | Action::EventRead | Action::AlignmentRead
        ),
        "maintainer" => matches!(
            action,
            Action::IssueRead
                | Action::IssueCreate
                | Action::IssueUpdate
                | Action::IssueComment
                | Action::IssueStatus
                | Action::IssueAssign
                | Action::IssueLink
                | Action::IssueArchive
                | Action::LabelManage
                | Action::ExternalWrite
                | Action::EventRead
                | Action::AlignmentRead
                | Action::AlignmentWrite
        ),
        "contributor" => matches!(
            action,
            Action::IssueRead
                | Action::IssueCreate
                | Action::IssueUpdate
                | Action::IssueComment
                | Action::IssueStatus
                | Action::IssueLink
                | Action::ExternalWrite
                | Action::AlignmentRead
                | Action::AlignmentWrite
        ),
        "commenter" => matches!(
            action,
            Action::IssueRead | Action::IssueComment | Action::AlignmentRead
        ),
        _ => false,
    }
}

async fn create_project(
    state: &AppState,
    ctx: &AuthContext,
    input: CreateProjectInput,
) -> Result<ProjectView> {
    authorize(&state.pool, ctx, Action::ProjectManage, None, None)
        .await
        .map_err(anyhow_from_tracker)?;
    validate_project_key(&input.key)?;
    let workspace_id = ctx.workspace_id.clone();
    let project_id = new_id();
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("INSERT INTO projects (project_id, workspace_id, key, name, status, next_issue_number, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?6, ?7)")
        .bind(&project_id)
        .bind(&workspace_id)
        .bind(&input.key)
        .bind(&input.name)
        .bind(&input.status)
        .bind(&now)
        .bind(json_string(&input.metadata)?)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &workspace_id,
        Some(&project_id),
        "project",
        &project_id,
        None,
        &ctx.actor_id,
        "project.created",
        json!({"key": input.key, "name": input.name}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    tx.commit().await?;
    get_project_view(&state.pool, &ctx.workspace_id, &input.key).await
}

async fn update_project(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    input: UpdateProjectInput,
) -> Result<ProjectView> {
    let current = project_lookup(&state.pool, &ctx.workspace_id, key).await?;
    authorize(
        &state.pool,
        ctx,
        Action::ProjectManage,
        Some(&current.project_id),
        Some(&current.key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let row = sqlx::query("SELECT * FROM projects WHERE project_id = ?1")
        .bind(&current.project_id)
        .fetch_one(&state.pool)
        .await?;
    let old_name: String = row.try_get("name")?;
    let old_status: String = row.try_get("status")?;
    let old_metadata: String = row.try_get("metadata_json")?;
    let name = input.name.unwrap_or(old_name.clone());
    let status = input.status.unwrap_or(old_status.clone());
    let metadata = input
        .metadata
        .map(|v| json_string(&v))
        .transpose()?
        .unwrap_or(old_metadata);
    let now = now()?;
    let workspace_id = ctx.workspace_id.clone();
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE projects SET name = ?1, status = ?2, metadata_json = ?3, updated_at = ?4 WHERE project_id = ?5")
        .bind(&name)
        .bind(&status)
        .bind(&metadata)
        .bind(&now)
        .bind(&current.project_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(&mut tx, &workspace_id, Some(&current.project_id), "project", &current.project_id, None, &ctx.actor_id, if status == "archived" { "project.archived" } else { "project.updated" }, json!({"changes": {"name": {"from": old_name, "to": name}, "status": {"from": old_status, "to": status}}}), Some(&ctx.request_id), None).await?;
    tx.commit().await?;
    get_project_view(&state.pool, &ctx.workspace_id, key).await
}

async fn validate_create_issue_input(
    state: &AppState,
    ctx: &AuthContext,
    input: &CreateIssueInput,
) -> Result<()> {
    prepare_create_issue_input(state, ctx, input).await?;
    Ok(())
}

#[derive(Debug, Clone)]
struct PreparedCreateIssue {
    workspace_id: String,
    project_id: String,
    project_key: String,
    assignee_id: Option<String>,
}

async fn prepare_create_issue_input(
    state: &AppState,
    ctx: &AuthContext,
    input: &CreateIssueInput,
) -> Result<PreparedCreateIssue> {
    if input.title.trim().is_empty() {
        return Err(anyhow!("title is required"));
    }
    if input.body.len() > 1024 * 1024 {
        return Err(anyhow!("issue.body exceeds 1 MiB"));
    }
    let project_key = input
        .project
        .clone()
        .unwrap_or_else(|| state.config.defaults.project.clone());
    validate_project_key(&project_key)?;
    ensure_project_allowed(ctx, &project_key).map_err(anyhow_from_tracker)?;
    if !state
        .config
        .statuses
        .contains_key(&state.config.defaults.status)
    {
        return Err(anyhow!("default status is invalid"));
    }
    if let Some(priority) = &input.priority {
        validate_priority(state, priority)?;
    }
    if input.labels.len() > 50 {
        return Err(anyhow!("labels per issue exceeds 50"));
    }
    for label in &input.labels {
        validate_label_name(label)?;
    }
    json_string(&input.metadata)?;
    validate_external(&input.external)?;
    let project = project_lookup(&state.pool, &ctx.workspace_id, &project_key).await?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueCreate,
        Some(&project.project_id),
        Some(&project.key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let assignee_id = if let Some(handle) = &input.assignee {
        Some(get_active_assignee_id(&state.pool, &ctx.workspace_id, handle).await?)
    } else {
        None
    };
    Ok(PreparedCreateIssue {
        workspace_id: ctx.workspace_id.clone(),
        project_id: project.project_id,
        project_key: project.key,
        assignee_id,
    })
}

async fn create_issue(
    state: &AppState,
    ctx: &AuthContext,
    input: CreateIssueInput,
) -> Result<IssueView> {
    let prepared = prepare_create_issue_input(state, ctx, &input).await?;
    let mut tx = state.pool.begin().await?;
    let key = create_issue_tx(state, ctx, input, &prepared, &mut tx).await?;
    tx.commit().await?;
    get_issue_view(&state.pool, &key, ctx).await
}

async fn create_issue_tx(
    state: &AppState,
    ctx: &AuthContext,
    input: CreateIssueInput,
    prepared: &PreparedCreateIssue,
    tx: &mut Transaction<'_, sqlx::Sqlite>,
) -> Result<String> {
    let issue_id = new_id();
    let now = now()?;
    let number: i64 = sqlx::query_scalar(
        "UPDATE projects
         SET next_issue_number = next_issue_number + 1, updated_at = ?1
         WHERE project_id = ?2
         RETURNING next_issue_number - 1",
    )
    .bind(&now)
    .bind(&prepared.project_id)
    .fetch_one(&mut **tx)
    .await?;
    let key = format!("{}-{}", prepared.project_key, number);
    sqlx::query("INSERT INTO issues (issue_id, project_id, number, key, title, body, status, priority, assignee_user_id, reporter_actor_id, created_at, updated_at, metadata_json, external_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, ?12, ?13)")
        .bind(&issue_id)
        .bind(&prepared.project_id)
        .bind(number)
        .bind(&key)
        .bind(&input.title)
        .bind(&input.body)
        .bind(&state.config.defaults.status)
        .bind(&input.priority)
        .bind(&prepared.assignee_id)
        .bind(&ctx.actor_id)
        .bind(&now)
        .bind(json_string(&input.metadata)?)
        .bind(json_string(&input.external)?)
        .execute(&mut **tx)
        .await?;
    for label in &input.labels {
        let label_id = ensure_label_tx(tx, &prepared.workspace_id, label).await?;
        sqlx::query("INSERT OR IGNORE INTO issue_labels (issue_id, label_id, created_at, created_by_actor_id) VALUES (?1, ?2, ?3, ?4)")
            .bind(&issue_id)
            .bind(label_id)
            .bind(&now)
            .bind(&ctx.actor_id)
            .execute(&mut **tx)
            .await?;
    }
    record_event_tx(tx, &prepared.workspace_id, Some(&prepared.project_id), "issue", &issue_id, Some(&issue_id), &ctx.actor_id, "issue.created", json!({"key": key, "title": input.title, "status": state.config.defaults.status, "priority": input.priority}), Some(&ctx.request_id), Some(&input.external)).await?;
    update_search_tx(tx, &issue_id).await?;
    Ok(key)
}

async fn update_issue(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    input: UpdateIssueInput,
) -> Result<IssueView> {
    update_issue_with_action(state, ctx, key, input, Action::IssueUpdate).await
}

async fn update_issue_with_action(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    input: UpdateIssueInput,
    action: Action,
) -> Result<IssueView> {
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        action,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let row = sqlx::query("SELECT * FROM issues WHERE issue_id = ?1")
        .bind(&issue.issue_id)
        .fetch_one(&state.pool)
        .await?;
    let old_title: String = row.try_get("title")?;
    let old_body: String = row.try_get("body")?;
    let old_priority: Option<String> = row.try_get("priority")?;
    let old_assignee: Option<String> = row.try_get("assignee_user_id")?;
    let title = input.title.unwrap_or(old_title.clone());
    if title.trim().is_empty() {
        return Err(anyhow!("title is required"));
    }
    let body = input.body.unwrap_or(old_body.clone());
    if body.len() > 1024 * 1024 {
        return Err(anyhow!("issue.body exceeds 1 MiB"));
    }
    let priority = input.priority.unwrap_or(old_priority.clone());
    if let Some(priority) = &priority {
        validate_priority(state, priority)?;
    }
    let assignee = match input.assignee {
        Some(Some(handle)) => {
            Some(get_active_assignee_id(&state.pool, &ctx.workspace_id, &handle).await?)
        }
        Some(None) => None,
        None => old_assignee.clone(),
    };
    let metadata = if let Some(metadata) = input.metadata {
        json_string(&metadata)?
    } else {
        row.try_get("metadata_json")?
    };
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE issues SET title = ?1, body = ?2, priority = ?3, assignee_user_id = ?4, metadata_json = ?5, updated_at = ?6 WHERE issue_id = ?7")
        .bind(&title)
        .bind(&body)
        .bind(&priority)
        .bind(&assignee)
        .bind(&metadata)
        .bind(&now)
        .bind(&issue.issue_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(&mut tx, &issue.workspace_id, Some(&issue.project_id), "issue", &issue.issue_id, Some(&issue.issue_id), &ctx.actor_id, "issue.updated", json!({"changes": {"title": {"from": old_title, "to": title}, "priority": {"from": old_priority, "to": priority}, "assignee_user_id": {"from": old_assignee, "to": assignee}}}), Some(&ctx.request_id), None).await?;
    update_search_tx(&mut tx, &issue.issue_id).await?;
    tx.commit().await?;
    get_issue_view(&state.pool, key, ctx).await
}

async fn change_status(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    input: StatusInput,
) -> Result<IssueView> {
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueStatus,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let status_cfg = state
        .config
        .statuses
        .get(&input.status)
        .ok_or_else(|| anyhow!("invalid status: {}", input.status))?;
    let closed_at = if status_cfg.closed {
        Some(now()?)
    } else {
        None
    };
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "UPDATE issues SET status = ?1, closed_at = ?2, updated_at = ?3 WHERE issue_id = ?4",
    )
    .bind(&input.status)
    .bind(&closed_at)
    .bind(&now)
    .bind(&issue.issue_id)
    .execute(&mut *tx)
    .await?;
    record_event_tx(
        &mut tx,
        &issue.workspace_id,
        Some(&issue.project_id),
        "issue",
        &issue.issue_id,
        Some(&issue.issue_id),
        &ctx.actor_id,
        "issue.status_changed",
        json!({"from": issue.status, "to": input.status, "reason": input.reason}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    update_search_tx(&mut tx, &issue.issue_id).await?;
    tx.commit().await?;
    get_issue_view(&state.pool, key, ctx).await
}

async fn assign_issue(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    input: AssignInput,
) -> Result<IssueView> {
    update_issue_with_action(
        state,
        ctx,
        key,
        UpdateIssueInput {
            title: None,
            body: None,
            priority: None,
            assignee: Some(input.assignee),
            metadata: None,
        },
        Action::IssueAssign,
    )
    .await
}

async fn archive_issue(state: &AppState, ctx: &AuthContext, key: &str) -> Result<IssueView> {
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueArchive,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE issues SET archived_at = ?1, updated_at = ?1 WHERE issue_id = ?2")
        .bind(&now)
        .bind(&issue.issue_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &issue.workspace_id,
        Some(&issue.project_id),
        "issue",
        &issue.issue_id,
        Some(&issue.issue_id),
        &ctx.actor_id,
        "issue.archived",
        json!({"key": key}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    tx.commit().await?;
    get_issue_view(&state.pool, key, ctx).await
}

async fn add_comment(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    input: CommentInput,
) -> Result<CommentView> {
    if input.body.trim().is_empty() {
        return Err(anyhow!("comment body is required"));
    }
    if input.body.len() > 1024 * 1024 {
        return Err(anyhow!("comment.body exceeds 1 MiB"));
    }
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueComment,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let comment_id = new_id();
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("INSERT INTO comments (comment_id, issue_id, author_actor_id, body, created_at, metadata_json, external_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")
        .bind(&comment_id)
        .bind(&issue.issue_id)
        .bind(&ctx.actor_id)
        .bind(&input.body)
        .bind(&now)
        .bind(json_string(&input.metadata)?)
        .bind(json_string(&input.external)?)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &issue.workspace_id,
        Some(&issue.project_id),
        "comment",
        &comment_id,
        Some(&issue.issue_id),
        &ctx.actor_id,
        "comment.created",
        json!({"issue": key, "body_len": input.body.len()}),
        Some(&ctx.request_id),
        Some(&input.external),
    )
    .await?;
    tx.commit().await?;
    get_comment_view(&state.pool, &comment_id).await
}

async fn get_alignment_review(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
) -> Result<AlignmentReviewView> {
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::AlignmentRead,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    get_alignment_review_view(&state.pool, &issue.issue_id).await
}

async fn submit_alignment_review(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    input: AlignmentSubmitInput,
) -> Result<AlignmentReviewView> {
    if input.summary.trim().is_empty() {
        return Err(anyhow!("alignment.summary is required"));
    }
    json_string(&input.evidence)?;
    json_string(&input.notes)?;
    json_string(&input.metadata)?;
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::AlignmentWrite,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let existing: Option<(String, String)> =
        sqlx::query_as("SELECT review_id, status FROM alignment_reviews WHERE issue_id = ?1")
            .bind(&issue.issue_id)
            .fetch_optional(&state.pool)
            .await?;
    let review_id = existing
        .as_ref()
        .map(|(id, _)| id.clone())
        .unwrap_or_else(new_id);
    let now = now()?;
    let action = if existing.is_some() {
        "alignment_review.updated"
    } else {
        "alignment_review.submitted"
    };
    let mut tx = state.pool.begin().await?;
    if existing.is_some() {
        sqlx::query("UPDATE alignment_reviews SET status = 'submitted', summary = ?1, evidence_json = ?2, notes_json = ?3, decision = NULL, rationale = NULL, submitted_by_actor_id = ?4, decided_by_actor_id = NULL, submitted_at = ?5, updated_at = ?5, decided_at = NULL, metadata_json = ?6 WHERE review_id = ?7")
            .bind(&input.summary)
            .bind(json_string(&input.evidence)?)
            .bind(json_string(&input.notes)?)
            .bind(&ctx.actor_id)
            .bind(&now)
            .bind(json_string(&input.metadata)?)
            .bind(&review_id)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query("INSERT INTO alignment_reviews (review_id, issue_id, status, summary, evidence_json, notes_json, submitted_by_actor_id, submitted_at, updated_at, metadata_json) VALUES (?1, ?2, 'submitted', ?3, ?4, ?5, ?6, ?7, ?7, ?8)")
            .bind(&review_id)
            .bind(&issue.issue_id)
            .bind(&input.summary)
            .bind(json_string(&input.evidence)?)
            .bind(json_string(&input.notes)?)
            .bind(&ctx.actor_id)
            .bind(&now)
            .bind(json_string(&input.metadata)?)
            .execute(&mut *tx)
            .await?;
    }
    record_event_tx(
        &mut tx,
        &issue.workspace_id,
        Some(&issue.project_id),
        "alignment_review",
        &review_id,
        Some(&issue.issue_id),
        &ctx.actor_id,
        action,
        json!({"issue": key, "status": "submitted", "summary_len": input.summary.len()}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    tx.commit().await?;
    get_alignment_review_view(&state.pool, &issue.issue_id).await
}

async fn decide_alignment_review(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    input: AlignmentDecisionInput,
) -> Result<AlignmentReviewView> {
    let decision = input.decision.trim();
    if !matches!(
        decision,
        "approved" | "changes_requested" | "rejected" | "needs_review"
    ) {
        return Err(anyhow!("invalid alignment decision: {decision}"));
    }
    json_string(&input.metadata)?;
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::AlignmentWrite,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let row = sqlx::query(
        "SELECT review_id, submitted_by_actor_id FROM alignment_reviews WHERE issue_id = ?1",
    )
    .bind(&issue.issue_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| anyhow!("alignment review not found: {key}"))?;
    let review_id: String = row.try_get("review_id")?;
    let submitted_by: String = row.try_get("submitted_by_actor_id")?;
    if submitted_by == ctx.actor_id {
        return Err(anyhow_from_tracker(IssueTrackerError::Forbidden {
            required: "independent alignment reviewer".to_string(),
        }));
    }
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE alignment_reviews SET status = ?1, decision = ?1, rationale = ?2, decided_by_actor_id = ?3, decided_at = ?4, updated_at = ?4, metadata_json = ?5 WHERE review_id = ?6")
        .bind(decision)
        .bind(&input.rationale)
        .bind(&ctx.actor_id)
        .bind(&now)
        .bind(json_string(&input.metadata)?)
        .bind(&review_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &issue.workspace_id,
        Some(&issue.project_id),
        "alignment_review",
        &review_id,
        Some(&issue.issue_id),
        &ctx.actor_id,
        "alignment_review.decided",
        json!({"issue": key, "decision": decision, "rationale": input.rationale}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    tx.commit().await?;
    get_alignment_review_view(&state.pool, &issue.issue_id).await
}

async fn list_comments(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    query: &ListQuery,
) -> Result<Page<CommentView>> {
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueRead,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let (limit, offset) = page_params(query)?;
    let archived = query.archived.unwrap_or(false);
    let sql = if archived {
        "SELECT comment_id FROM comments WHERE issue_id = ?1 ORDER BY created_at ASC LIMIT ?2 OFFSET ?3"
    } else {
        "SELECT comment_id FROM comments WHERE issue_id = ?1 AND archived_at IS NULL ORDER BY created_at ASC LIMIT ?2 OFFSET ?3"
    };
    let rows = sqlx::query(sql)
        .bind(&issue.issue_id)
        .bind(limit + 1)
        .bind(offset)
        .fetch_all(&state.pool)
        .await?;
    let (rows, next_cursor) = trim_page(rows, limit, offset);
    let mut items = Vec::new();
    for row in rows {
        items.push(get_comment_view(&state.pool, &row.try_get::<String, _>("comment_id")?).await?);
    }
    Ok(Page { items, next_cursor })
}

async fn update_comment(
    state: &AppState,
    ctx: &AuthContext,
    comment_id: &str,
    input: UpdateCommentInput,
) -> Result<CommentView> {
    if input.body.trim().is_empty() {
        return Err(anyhow!("comment body is required"));
    }
    if input.body.len() > 1024 * 1024 {
        return Err(anyhow!("comment.body exceeds 1 MiB"));
    }
    let row = sqlx::query("SELECT c.issue_id, i.project_id, p.workspace_id, p.key project_key FROM comments c JOIN issues i ON i.issue_id = c.issue_id JOIN projects p ON p.project_id = i.project_id WHERE c.comment_id = ?1")
        .bind(comment_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| anyhow!("comment not found: {comment_id}"))?;
    let issue_id: String = row.try_get("issue_id")?;
    let project_id: String = row.try_get("project_id")?;
    let workspace_id: String = row.try_get("workspace_id")?;
    let project_key: String = row.try_get("project_key")?;
    ensure_project_allowed(ctx, &project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueComment,
        Some(&project_id),
        Some(&project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE comments SET body = ?1, updated_at = ?2 WHERE comment_id = ?3")
        .bind(&input.body)
        .bind(&now)
        .bind(comment_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &workspace_id,
        Some(&project_id),
        "comment",
        comment_id,
        Some(&issue_id),
        &ctx.actor_id,
        "comment.updated",
        json!({"body_len": input.body.len()}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    tx.commit().await?;
    get_comment_view(&state.pool, comment_id).await
}

async fn archive_comment(
    state: &AppState,
    ctx: &AuthContext,
    comment_id: &str,
) -> Result<CommentView> {
    let row = sqlx::query("SELECT c.issue_id, i.project_id, p.workspace_id, p.key project_key FROM comments c JOIN issues i ON i.issue_id = c.issue_id JOIN projects p ON p.project_id = i.project_id WHERE c.comment_id = ?1")
        .bind(comment_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| anyhow!("comment not found: {comment_id}"))?;
    let issue_id: String = row.try_get("issue_id")?;
    let project_id: String = row.try_get("project_id")?;
    let workspace_id: String = row.try_get("workspace_id")?;
    let project_key: String = row.try_get("project_key")?;
    ensure_project_allowed(ctx, &project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueComment,
        Some(&project_id),
        Some(&project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE comments SET archived_at = ?1, updated_at = ?1 WHERE comment_id = ?2")
        .bind(&now)
        .bind(comment_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &workspace_id,
        Some(&project_id),
        "comment",
        comment_id,
        Some(&issue_id),
        &ctx.actor_id,
        "comment.archived",
        json!({"comment_id": comment_id}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    tx.commit().await?;
    get_comment_view(&state.pool, comment_id).await
}

async fn set_external_refs(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    external: Value,
) -> Result<IssueView> {
    validate_external(&external)?;
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::ExternalWrite,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let old: String = sqlx::query_scalar("SELECT external_json FROM issues WHERE issue_id = ?1")
        .bind(&issue.issue_id)
        .fetch_one(&state.pool)
        .await?;
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE issues SET external_json = ?1, updated_at = ?2 WHERE issue_id = ?3")
        .bind(json_string(&external)?)
        .bind(&now)
        .bind(&issue.issue_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &issue.workspace_id,
        Some(&issue.project_id),
        "issue",
        &issue.issue_id,
        Some(&issue.issue_id),
        &ctx.actor_id,
        "issue.external_updated",
        json!({"from": parse_json::<Value>(old)?, "to": external}),
        Some(&ctx.request_id),
        Some(&external),
    )
    .await?;
    tx.commit().await?;
    get_issue_view(&state.pool, key, ctx).await
}

async fn create_label(state: &AppState, ctx: &AuthContext, input: LabelInput) -> Result<LabelView> {
    authorize(&state.pool, ctx, Action::LabelManage, None, None)
        .await
        .map_err(anyhow_from_tracker)?;
    validate_label_name(&input.name)?;
    let workspace_id = ctx.workspace_id.clone();
    let label_id = new_id();
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("INSERT INTO labels (label_id, workspace_id, name, color, description, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, '{}')")
        .bind(&label_id)
        .bind(&workspace_id)
        .bind(&input.name)
        .bind(&input.color)
        .bind(&input.description)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &workspace_id,
        None,
        "label",
        &label_id,
        None,
        &ctx.actor_id,
        "label.created",
        json!({"name": input.name}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    tx.commit().await?;
    get_label_view(&state.pool, &ctx.workspace_id, &input.name).await
}

async fn add_label_to_issue(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    label: &str,
) -> Result<IssueView> {
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueUpdate,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    let label_id = ensure_label_tx(&mut tx, &issue.workspace_id, label).await?;
    sqlx::query("INSERT OR IGNORE INTO issue_labels (issue_id, label_id, created_at, created_by_actor_id) VALUES (?1, ?2, ?3, ?4)")
        .bind(&issue.issue_id)
        .bind(&label_id)
        .bind(&now)
        .bind(&ctx.actor_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &issue.workspace_id,
        Some(&issue.project_id),
        "issue",
        &issue.issue_id,
        Some(&issue.issue_id),
        &ctx.actor_id,
        "issue.labeled",
        json!({"label": label}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    update_search_tx(&mut tx, &issue.issue_id).await?;
    tx.commit().await?;
    get_issue_view(&state.pool, key, ctx).await
}

async fn remove_label_from_issue(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    label: &str,
) -> Result<IssueView> {
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueUpdate,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let label_id = get_label_id(&state.pool, &ctx.workspace_id, label).await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM issue_labels WHERE issue_id = ?1 AND label_id = ?2")
        .bind(&issue.issue_id)
        .bind(&label_id)
        .execute(&mut *tx)
        .await?;
    record_event_tx(
        &mut tx,
        &issue.workspace_id,
        Some(&issue.project_id),
        "issue",
        &issue.issue_id,
        Some(&issue.issue_id),
        &ctx.actor_id,
        "issue.unlabeled",
        json!({"label": label}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    update_search_tx(&mut tx, &issue.issue_id).await?;
    tx.commit().await?;
    get_issue_view(&state.pool, key, ctx).await
}

async fn link_issue(
    state: &AppState,
    ctx: &AuthContext,
    key: &str,
    input: LinkInput,
) -> Result<LinkView> {
    if key == input.target {
        return Err(anyhow!("source and target issue must differ"));
    }
    validate_link_type(&input.link_type)?;
    let source = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    let target = issue_lookup(&state.pool, &ctx.workspace_id, &input.target).await?;
    ensure_project_allowed(ctx, &source.project_key).map_err(anyhow_from_tracker)?;
    ensure_project_allowed(ctx, &target.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueLink,
        Some(&source.project_id),
        Some(&source.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let link_id = new_id();
    let now = now()?;
    let mut tx = state.pool.begin().await?;
    let result = sqlx::query("INSERT OR IGNORE INTO issue_links (link_id, source_issue_id, target_issue_id, link_type, created_at, created_by_actor_id, metadata_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")
        .bind(&link_id)
        .bind(&source.issue_id)
        .bind(&target.issue_id)
        .bind(&input.link_type)
        .bind(&now)
        .bind(&ctx.actor_id)
        .bind(json_string(&input.metadata)?)
        .execute(&mut *tx)
        .await?;
    if result.rows_affected() == 0 {
        return Err(IssueTrackerError::Conflict {
            message: "issue link already exists".to_string(),
        }
        .into());
    }
    record_event_tx(
        &mut tx,
        &source.workspace_id,
        Some(&source.project_id),
        "issue_link",
        &link_id,
        Some(&source.issue_id),
        &ctx.actor_id,
        "issue.linked",
        json!({"source": key, "target": input.target, "type": input.link_type}),
        Some(&ctx.request_id),
        None,
    )
    .await?;
    tx.commit().await?;
    get_link_view(&state.pool, &link_id).await
}

async fn list_links(state: &AppState, ctx: &AuthContext, key: &str) -> Result<Vec<LinkView>> {
    let issue = issue_lookup(&state.pool, &ctx.workspace_id, key).await?;
    ensure_project_allowed(ctx, &issue.project_key).map_err(anyhow_from_tracker)?;
    authorize(
        &state.pool,
        ctx,
        Action::IssueRead,
        Some(&issue.project_id),
        Some(&issue.project_key),
    )
    .await
    .map_err(anyhow_from_tracker)?;
    let rows = sqlx::query("SELECT link_id FROM issue_links WHERE source_issue_id = ?1 OR target_issue_id = ?1 ORDER BY created_at ASC")
        .bind(&issue.issue_id)
        .fetch_all(&state.pool)
        .await?;
    let mut out = Vec::new();
    for row in rows {
        out.push(get_link_view(&state.pool, &row.try_get::<String, _>("link_id")?).await?);
    }
    Ok(out)
}

async fn list_issues(
    state: &AppState,
    ctx: &AuthContext,
    query: &ListQuery,
) -> Result<Page<IssueView>> {
    authorize(&state.pool, ctx, Action::IssueRead, None, None)
        .await
        .map_err(anyhow_from_tracker)?;
    let (limit, offset) = page_params(query)?;
    let mut qb = QueryBuilder::new(
        r#"
        SELECT i.*, p.key project_key,
          aa.handle assignee_handle, aa.display_name assignee_display_name,
          ra.handle reporter_handle, ra.display_name reporter_display_name,
          GROUP_CONCAT(l.name, char(31)) labels_csv
        FROM issues i
        JOIN projects p ON p.project_id = i.project_id
        LEFT JOIN users aa ON aa.user_id = i.assignee_user_id
        LEFT JOIN actors ra ON ra.actor_id = i.reporter_actor_id
        LEFT JOIN issue_labels il ON il.issue_id = i.issue_id
        LEFT JOIN labels l ON l.label_id = il.label_id
        WHERE 1=1
        "#,
    );
    qb.push(" AND p.workspace_id = ")
        .push_bind(&ctx.workspace_id);
    let archived = query.archived.unwrap_or(false);
    if !archived {
        qb.push(" AND i.archived_at IS NULL");
    }
    if !ctx.project_allowlist.is_empty() {
        qb.push(" AND p.key IN (");
        let mut separated = qb.separated(", ");
        for project in &ctx.project_allowlist {
            separated.push_bind(project.clone());
        }
        separated.push_unseparated(")");
    }
    if let Some(project) = &query.project {
        ensure_project_allowed(ctx, project).map_err(anyhow_from_tracker)?;
        qb.push(" AND p.key = ").push_bind(project);
    }
    if let Some(status) = &query.status {
        qb.push(" AND i.status = ").push_bind(status);
    }
    if !query.statuses.is_empty() {
        qb.push(" AND i.status IN (");
        let mut separated = qb.separated(", ");
        for status in &query.statuses {
            separated.push_bind(status);
        }
        separated.push_unseparated(")");
    }
    if let Some(priority) = &query.priority {
        qb.push(" AND i.priority = ").push_bind(priority);
    }
    if let Some(assignee) = &query.assignee {
        qb.push(" AND aa.handle = ").push_bind(assignee);
    }
    if let Some(reporter) = &query.reporter {
        qb.push(" AND ra.handle = ").push_bind(reporter);
    }
    if let Some(label) = &query.label {
        qb.push(
            " AND EXISTS (SELECT 1 FROM issue_labels fil JOIN labels fl ON fl.label_id = fil.label_id WHERE fil.issue_id = i.issue_id AND fl.name = ",
        )
        .push_bind(label)
        .push(")");
    }
    for label in &query.labels {
        qb.push(
            " AND EXISTS (SELECT 1 FROM issue_labels fil JOIN labels fl ON fl.label_id = fil.label_id WHERE fil.issue_id = i.issue_id AND fl.name = ",
        )
        .push_bind(label)
        .push(")");
    }
    if let Some(q) = &query.q {
        qb.push(" AND i.issue_id IN (SELECT issue_id FROM issue_search WHERE issue_search MATCH ")
            .push_bind(fts_query(q))
            .push(")");
    }
    qb.push(" GROUP BY i.issue_id");
    match query.sort.as_deref().unwrap_or("updated_desc") {
        "created_asc" => qb.push(" ORDER BY i.created_at ASC, i.key ASC"),
        "updated_asc" => qb.push(" ORDER BY i.updated_at ASC, i.key ASC"),
        "key_asc" => qb.push(" ORDER BY p.key ASC, i.number ASC"),
        "key_desc" => qb.push(" ORDER BY p.key DESC, i.number DESC"),
        "created_desc" => qb.push(" ORDER BY i.created_at DESC, i.key DESC"),
        "updated_desc" => qb.push(" ORDER BY i.updated_at DESC, i.key DESC"),
        "priority_asc" => qb.push(" ORDER BY i.priority ASC, i.updated_at DESC, i.key DESC"),
        "priority_desc" => qb.push(" ORDER BY i.priority DESC, i.updated_at DESC, i.key DESC"),
        other => return Err(anyhow!("invalid sort: {other}")),
    };
    qb.push(" LIMIT ")
        .push_bind(limit + 1)
        .push(" OFFSET ")
        .push_bind(offset);
    let rows = qb.build().fetch_all(&state.pool).await?;
    let (rows, next_cursor) = trim_page(rows, limit, offset);
    let mut items = Vec::new();
    for row in rows {
        items.push(issue_from_row(row)?);
    }
    Ok(Page { items, next_cursor })
}

async fn get_issue_view(pool: &SqlitePool, key: &str, ctx: &AuthContext) -> Result<IssueView> {
    let row = sqlx::query(
        r#"
        SELECT i.*, p.key project_key,
          aa.handle assignee_handle, aa.display_name assignee_display_name,
          ra.handle reporter_handle, ra.display_name reporter_display_name
        FROM issues i
        JOIN projects p ON p.project_id = i.project_id
        LEFT JOIN users aa ON aa.user_id = i.assignee_user_id
        LEFT JOIN actors ra ON ra.actor_id = i.reporter_actor_id
        WHERE p.workspace_id = ?1 AND i.key = ?2
        "#,
    )
    .bind(&ctx.workspace_id)
    .bind(key)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("issue not found: {key}"))?;
    let project: String = row.try_get("project_key")?;
    ensure_project_allowed(ctx, &project).map_err(anyhow_from_tracker)?;
    let issue_id: String = row.try_get("issue_id")?;
    let labels_csv = issue_labels(pool, &issue_id).await?.join("\u{1f}");
    issue_from_row_with_labels(row, project, labels_csv)
}

fn issue_from_row(row: SqliteRow) -> Result<IssueView> {
    let project: String = row.try_get("project_key")?;
    let labels_csv = row
        .try_get::<Option<String>, _>("labels_csv")?
        .unwrap_or_default();
    issue_from_row_with_labels(row, project, labels_csv)
}

fn issue_from_row_with_labels(
    row: SqliteRow,
    project: String,
    labels_csv: String,
) -> Result<IssueView> {
    Ok(IssueView {
        id: row.try_get("issue_id")?,
        key: row.try_get("key")?,
        project,
        number: row.try_get("number")?,
        title: row.try_get("title")?,
        body: row.try_get("body")?,
        status: row.try_get("status")?,
        priority: row.try_get("priority")?,
        labels: labels_csv
            .split('\u{1f}')
            .filter(|label| !label.is_empty())
            .map(str::to_string)
            .collect(),
        assignee: optional_user(
            row.try_get("assignee_handle")?,
            row.try_get("assignee_display_name")?,
        ),
        reporter: optional_actor(
            row.try_get("reporter_handle")?,
            row.try_get("reporter_display_name")?,
        ),
        external: parse_json(row.try_get::<String, _>("external_json")?)?,
        metadata: parse_json(row.try_get::<String, _>("metadata_json")?)?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        closed_at: row.try_get("closed_at")?,
        archived_at: row.try_get("archived_at")?,
    })
}

async fn get_comment_view(pool: &SqlitePool, comment_id: &str) -> Result<CommentView> {
    let row = sqlx::query(
        r#"
        SELECT c.*, i.key issue_key, a.handle, a.display_name
        FROM comments c
        JOIN issues i ON i.issue_id = c.issue_id
        JOIN actors a ON a.actor_id = c.author_actor_id
        WHERE c.comment_id = ?1
        "#,
    )
    .bind(comment_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("comment not found: {comment_id}"))?;
    Ok(CommentView {
        id: row.try_get("comment_id")?,
        issue_key: row.try_get("issue_key")?,
        author: ActorLite {
            handle: row.try_get("handle")?,
            display_name: row.try_get("display_name")?,
        },
        body: row.try_get("body")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        archived_at: row.try_get("archived_at")?,
        metadata: parse_json(row.try_get::<String, _>("metadata_json")?)?,
        external: parse_json(row.try_get::<String, _>("external_json")?)?,
    })
}

async fn list_events(
    pool: &SqlitePool,
    ctx: &AuthContext,
    issue_id: Option<&str>,
    query: &ListQuery,
) -> Result<Page<EventView>> {
    let (limit, offset) = page_params(query)?;
    let mut qb = QueryBuilder::new("SELECT e.event_id FROM events e");
    if !ctx.project_allowlist.is_empty() {
        qb.push(" LEFT JOIN projects p ON p.project_id = e.project_id");
    }
    qb.push(" WHERE 1=1");
    qb.push(" AND e.workspace_id = ")
        .push_bind(&ctx.workspace_id);
    if let Some(issue_id) = issue_id {
        qb.push(" AND e.issue_id = ").push_bind(issue_id);
    } else {
        if !ctx.project_allowlist.is_empty() {
            qb.push(" AND p.key IN (");
            let mut separated = qb.separated(", ");
            for project in &ctx.project_allowlist {
                separated.push_bind(project.clone());
            }
            separated.push_unseparated(")");
        }
    }
    if issue_id.is_some() {
        qb.push(" ORDER BY e.created_at ASC");
    } else {
        qb.push(" ORDER BY e.created_at DESC");
    }
    qb.push(" LIMIT ")
        .push_bind(limit + 1)
        .push(" OFFSET ")
        .push_bind(offset);
    let rows = qb.build().fetch_all(pool).await?;
    let (rows, next_cursor) = trim_page(rows, limit, offset);
    let mut items = Vec::new();
    for row in rows {
        items.push(get_event_view(pool, &row.try_get::<String, _>("event_id")?).await?);
    }
    Ok(Page { items, next_cursor })
}

async fn get_event_view(pool: &SqlitePool, event_id: &str) -> Result<EventView> {
    let row = sqlx::query(
        r#"
        SELECT e.*, p.key project_key, i.key issue_key, a.handle, a.display_name
        FROM events e
        LEFT JOIN projects p ON p.project_id = e.project_id
        LEFT JOIN issues i ON i.issue_id = e.issue_id
        JOIN actors a ON a.actor_id = e.actor_id
        WHERE e.event_id = ?1
        "#,
    )
    .bind(event_id)
    .fetch_one(pool)
    .await?;
    Ok(EventView {
        id: row.try_get("event_id")?,
        project: row.try_get("project_key")?,
        entity_type: row.try_get("entity_type")?,
        entity_id: row.try_get("entity_id")?,
        issue_key: row.try_get("issue_key")?,
        actor: ActorLite {
            handle: row.try_get("handle")?,
            display_name: row.try_get("display_name")?,
        },
        action: row.try_get("action")?,
        payload: parse_json(row.try_get::<String, _>("payload_json")?)?,
        created_at: row.try_get("created_at")?,
        request_id: row.try_get("request_id")?,
        external: parse_json(row.try_get::<String, _>("external_json")?)?,
    })
}

async fn get_project_view(pool: &SqlitePool, workspace_id: &str, key: &str) -> Result<ProjectView> {
    let row = sqlx::query("SELECT * FROM projects WHERE workspace_id = ?1 AND key = ?2")
        .bind(workspace_id)
        .bind(key)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("project not found: {key}"))?;
    project_from_row(row)
}

fn project_from_row(row: SqliteRow) -> Result<ProjectView> {
    Ok(ProjectView {
        id: row.try_get("project_id")?,
        key: row.try_get("key")?,
        name: row.try_get("name")?,
        status: row.try_get("status")?,
        next_issue_number: row.try_get("next_issue_number")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        metadata: parse_json(row.try_get::<String, _>("metadata_json")?)?,
    })
}

fn label_from_row(row: SqliteRow) -> Result<LabelView> {
    Ok(LabelView {
        id: row.try_get("label_id")?,
        name: row.try_get("name")?,
        color: row.try_get("color")?,
        description: row.try_get("description")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        metadata: parse_json(row.try_get::<String, _>("metadata_json")?)?,
    })
}

async fn get_label_view(pool: &SqlitePool, workspace_id: &str, name: &str) -> Result<LabelView> {
    let row = sqlx::query("SELECT * FROM labels WHERE workspace_id = ?1 AND name = ?2")
        .bind(workspace_id)
        .bind(name)
        .fetch_one(pool)
        .await?;
    label_from_row(row)
}

async fn get_link_view(pool: &SqlitePool, link_id: &str) -> Result<LinkView> {
    let row = sqlx::query(
        r#"
        SELECT l.*, si.key source_key, ti.key target_key, a.handle, a.display_name
        FROM issue_links l
        JOIN issues si ON si.issue_id = l.source_issue_id
        JOIN issues ti ON ti.issue_id = l.target_issue_id
        JOIN actors a ON a.actor_id = l.created_by_actor_id
        WHERE l.link_id = ?1
        "#,
    )
    .bind(link_id)
    .fetch_one(pool)
    .await?;
    Ok(LinkView {
        id: row.try_get("link_id")?,
        source: row.try_get("source_key")?,
        target: row.try_get("target_key")?,
        link_type: row.try_get("link_type")?,
        created_at: row.try_get("created_at")?,
        created_by: ActorLite {
            handle: row.try_get("handle")?,
            display_name: row.try_get("display_name")?,
        },
        metadata: parse_json(row.try_get::<String, _>("metadata_json")?)?,
    })
}

async fn get_alignment_review_view(
    pool: &SqlitePool,
    issue_id: &str,
) -> Result<AlignmentReviewView> {
    let row = sqlx::query(
        "SELECT ar.*, i.key issue_key, sa.handle submitted_handle, sa.display_name submitted_name, da.handle decided_handle, da.display_name decided_name
         FROM alignment_reviews ar
         JOIN issues i ON i.issue_id = ar.issue_id
         JOIN actors sa ON sa.actor_id = ar.submitted_by_actor_id
         LEFT JOIN actors da ON da.actor_id = ar.decided_by_actor_id
         WHERE ar.issue_id = ?1",
    )
    .bind(issue_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("alignment review not found"))?;
    Ok(AlignmentReviewView {
        id: row.try_get("review_id")?,
        issue_key: row.try_get("issue_key")?,
        status: row.try_get("status")?,
        summary: row.try_get("summary")?,
        evidence: parse_json(row.try_get::<String, _>("evidence_json")?)?,
        notes: parse_json(row.try_get::<String, _>("notes_json")?)?,
        decision: row.try_get("decision")?,
        rationale: row.try_get("rationale")?,
        submitted_by: ActorLite {
            handle: row.try_get("submitted_handle")?,
            display_name: row.try_get("submitted_name")?,
        },
        decided_by: match row.try_get::<Option<String>, _>("decided_handle")? {
            Some(handle) => Some(ActorLite {
                handle,
                display_name: row.try_get::<String, _>("decided_name")?,
            }),
            None => None,
        },
        submitted_at: row.try_get("submitted_at")?,
        updated_at: row.try_get("updated_at")?,
        decided_at: row.try_get("decided_at")?,
        metadata: parse_json(row.try_get::<String, _>("metadata_json")?)?,
    })
}

#[derive(Debug)]
struct IssueLookup {
    issue_id: String,
    project_id: String,
    workspace_id: String,
    project_key: String,
    status: String,
}

async fn issue_lookup(pool: &SqlitePool, workspace_id: &str, key: &str) -> Result<IssueLookup> {
    let row = sqlx::query("SELECT i.issue_id, i.status, i.project_id, p.workspace_id, p.key project_key FROM issues i JOIN projects p ON p.project_id = i.project_id WHERE p.workspace_id = ?1 AND i.key = ?2")
        .bind(workspace_id)
        .bind(key)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("issue not found: {key}"))?;
    Ok(IssueLookup {
        issue_id: row.try_get("issue_id")?,
        project_id: row.try_get("project_id")?,
        workspace_id: row.try_get("workspace_id")?,
        project_key: row.try_get("project_key")?,
        status: row.try_get("status")?,
    })
}

#[derive(Debug)]
struct ProjectLookup {
    project_id: String,
    key: String,
}

async fn project_lookup(pool: &SqlitePool, workspace_id: &str, key: &str) -> Result<ProjectLookup> {
    let row =
        sqlx::query("SELECT project_id, key FROM projects WHERE workspace_id = ?1 AND key = ?2 AND status != 'archived'")
            .bind(workspace_id)
            .bind(key)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| anyhow!("project not found: {key}"))?;
    Ok(ProjectLookup {
        project_id: row.try_get("project_id")?,
        key: row.try_get("key")?,
    })
}

async fn get_workspace_id(pool: &SqlitePool) -> Result<String> {
    Ok(
        sqlx::query_scalar("SELECT workspace_id FROM workspaces LIMIT 1")
            .fetch_one(pool)
            .await?,
    )
}

async fn get_workspace_id_by_name_or_id(pool: &SqlitePool, workspace: &str) -> Result<String> {
    sqlx::query_scalar(
        "SELECT workspace_id FROM workspaces WHERE workspace_id = ?1 OR name = ?1 LIMIT 1",
    )
    .bind(workspace)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("workspace not found: {workspace}"))
}

async fn get_workspace_name(pool: &SqlitePool, workspace_id: &str) -> Result<String> {
    sqlx::query_scalar("SELECT name FROM workspaces WHERE workspace_id = ?1")
        .bind(workspace_id)
        .fetch_one(pool)
        .await
        .map_err(Into::into)
}

async fn resolve_token_workspace(pool: &SqlitePool, token_id: &str) -> Result<String> {
    sqlx::query_scalar(
        "SELECT a.workspace_id FROM tokens t JOIN actors a ON a.actor_id = t.actor_id WHERE t.token_id = ?1",
    )
    .bind(token_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("token not found: {token_id}"))
}

async fn resolve_required_workspace_arg(
    pool: &SqlitePool,
    workspace: Option<&str>,
) -> Result<String> {
    let workspace = workspace.ok_or_else(|| anyhow!("--workspace is required"))?;
    get_workspace_id_by_name_or_id(pool, workspace).await
}

async fn get_project_id(pool: &SqlitePool, key: &str) -> Result<String> {
    sqlx::query_scalar("SELECT project_id FROM projects WHERE key = ?1")
        .bind(key)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("project not found: {key}"))
}

async fn get_project_id_in_workspace(
    pool: &SqlitePool,
    workspace_id: &str,
    key: &str,
) -> Result<String> {
    sqlx::query_scalar("SELECT project_id FROM projects WHERE workspace_id = ?1 AND key = ?2")
        .bind(workspace_id)
        .bind(key)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("project not found: {key}"))
}

async fn get_actor_id(pool: &SqlitePool, handle: &str) -> Result<String> {
    sqlx::query_scalar("SELECT actor_id FROM actors WHERE handle = ?1")
        .bind(handle)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("actor not found: {handle}"))
}

async fn get_actor_id_in_workspace(
    pool: &SqlitePool,
    workspace_id: &str,
    handle: &str,
) -> Result<String> {
    sqlx::query_scalar("SELECT actor_id FROM actors WHERE workspace_id = ?1 AND handle = ?2")
        .bind(workspace_id)
        .bind(handle)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("actor not found: {handle}"))
}

async fn get_active_assignee_id(
    pool: &SqlitePool,
    workspace_id: &str,
    handle: &str,
) -> Result<String> {
    let row =
        sqlx::query("SELECT user_id, status FROM users WHERE workspace_id = ?1 AND handle = ?2")
            .bind(workspace_id)
            .bind(handle)
            .fetch_optional(pool)
            .await?;
    let Some(row) = row else {
        return Err(IssueTrackerError::Validation {
            field: "assignee".to_string(),
            message: format!("active user not found: {handle}"),
        }
        .into());
    };
    let status: String = row.try_get("status")?;
    if status != "active" {
        return Err(IssueTrackerError::Validation {
            field: "assignee".to_string(),
            message: format!("user is not active: {handle}"),
        }
        .into());
    }
    Ok(row.try_get("user_id")?)
}

async fn issue_labels(pool: &SqlitePool, issue_id: &str) -> Result<Vec<String>> {
    let rows = sqlx::query("SELECT l.name FROM issue_labels il JOIN labels l ON l.label_id = il.label_id WHERE il.issue_id = ?1 ORDER BY l.name")
        .bind(issue_id)
        .fetch_all(pool)
        .await?;
    rows.into_iter()
        .map(|r| r.try_get("name").map_err(anyhow::Error::from))
        .collect()
}

async fn get_label_id(pool: &SqlitePool, workspace_id: &str, name: &str) -> Result<String> {
    sqlx::query_scalar("SELECT label_id FROM labels WHERE workspace_id = ?1 AND name = ?2")
        .bind(workspace_id)
        .bind(name)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("label not found: {name}"))
}

async fn ensure_label_tx(
    tx: &mut Transaction<'_, sqlx::Sqlite>,
    workspace_id: &str,
    name: &str,
) -> Result<String> {
    validate_label_name(name)?;
    if let Some(label_id) =
        sqlx::query_scalar::<_, String>("SELECT label_id FROM labels WHERE name = ?1")
            .bind(name)
            .fetch_optional(&mut **tx)
            .await?
    {
        return Ok(label_id);
    }
    let label_id = new_id();
    let now = now()?;
    sqlx::query("INSERT INTO labels (label_id, workspace_id, name, created_at, updated_at, metadata_json) VALUES (?1, ?2, ?3, ?4, ?4, '{}')")
        .bind(&label_id)
        .bind(workspace_id)
        .bind(name)
        .bind(&now)
        .execute(&mut **tx)
        .await?;
    Ok(label_id)
}

async fn update_search_tx(tx: &mut Transaction<'_, sqlx::Sqlite>, issue_id: &str) -> Result<()> {
    let row = sqlx::query("SELECT key, title, body FROM issues WHERE issue_id = ?1")
        .bind(issue_id)
        .fetch_one(&mut **tx)
        .await?;
    let labels: Vec<String> = sqlx::query("SELECT l.name FROM issue_labels il JOIN labels l ON l.label_id = il.label_id WHERE il.issue_id = ?1")
        .bind(issue_id)
        .fetch_all(&mut **tx)
        .await?
        .into_iter()
        .map(|r| r.try_get::<String, _>("name").unwrap_or_default())
        .collect();
    sqlx::query("DELETE FROM issue_search WHERE issue_id = ?1")
        .bind(issue_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO issue_search (issue_id, key, title, body, labels) VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .bind(issue_id)
    .bind(row.try_get::<String, _>("key")?)
    .bind(row.try_get::<String, _>("title")?)
    .bind(row.try_get::<String, _>("body")?)
    .bind(labels.join(" "))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn record_event_pool(
    pool: &SqlitePool,
    workspace_id: &str,
    project_id: Option<&str>,
    entity_type: &str,
    entity_id: &str,
    issue_id: Option<&str>,
    actor_id: &str,
    action: &str,
    payload: Value,
    request_id: Option<&str>,
    external: Option<&Value>,
) -> Result<()> {
    sqlx::query("INSERT INTO events (event_id, workspace_id, project_id, entity_type, entity_id, issue_id, actor_id, action, payload_json, created_at, request_id, external_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)")
        .bind(new_id())
        .bind(workspace_id)
        .bind(project_id)
        .bind(entity_type)
        .bind(entity_id)
        .bind(issue_id)
        .bind(actor_id)
        .bind(action)
        .bind(json_string(&payload)?)
        .bind(now()?)
        .bind(request_id)
        .bind(json_string(external.unwrap_or(&json!({})))?)
        .execute(pool)
        .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn record_event_tx(
    tx: &mut Transaction<'_, sqlx::Sqlite>,
    workspace_id: &str,
    project_id: Option<&str>,
    entity_type: &str,
    entity_id: &str,
    issue_id: Option<&str>,
    actor_id: &str,
    action: &str,
    payload: Value,
    request_id: Option<&str>,
    external: Option<&Value>,
) -> Result<()> {
    sqlx::query("INSERT INTO events (event_id, workspace_id, project_id, entity_type, entity_id, issue_id, actor_id, action, payload_json, created_at, request_id, external_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)")
        .bind(new_id())
        .bind(workspace_id)
        .bind(project_id)
        .bind(entity_type)
        .bind(entity_id)
        .bind(issue_id)
        .bind(actor_id)
        .bind(action)
        .bind(json_string(&payload)?)
        .bind(now()?)
        .bind(request_id)
        .bind(json_string(external.unwrap_or(&json!({})))?)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn record_system_event(
    state: &AppState,
    workspace_id: &str,
    action: &str,
    entity_type: &str,
    entity_id: &str,
    payload: Value,
) -> Result<()> {
    let system_id = get_actor_id_in_workspace(&state.pool, workspace_id, "system").await?;
    record_event_pool(
        &state.pool,
        workspace_id,
        None,
        entity_type,
        entity_id,
        None,
        &system_id,
        action,
        payload,
        None,
        None,
    )
    .await
}

async fn db_status(pool: &SqlitePool) -> Result<Value> {
    let tables = [
        "workspaces",
        "projects",
        "actors",
        "tokens",
        "issues",
        "comments",
        "events",
    ];
    let mut counts = Map::new();
    for table in tables {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        let count: i64 = sqlx::query_scalar(&sql).fetch_one(pool).await?;
        counts.insert(table.to_string(), json!(count));
    }
    Ok(json!({"ok": true, "counts": counts}))
}

fn import_preview(file: &Path) -> Result<Value> {
    let items = parse_import_file(file)?;
    Ok(json!({"valid": true, "count": items.len(), "errors": []}))
}

async fn import_run(state: &AppState, file: &Path, workspace_id: &str) -> Result<Value> {
    let items = parse_import_file(file)?;
    let workspace_name = get_workspace_name(&state.pool, workspace_id).await?;
    let system_actor_id = get_actor_id_in_workspace(&state.pool, workspace_id, "system").await?;
    let system = AuthContext {
        request_id: new_id(),
        actor_id: system_actor_id.clone(),
        actor_handle: "system".to_string(),
        actor_kind: ActorKind::System,
        workspace_id: workspace_id.to_string(),
        workspace_name,
        token_id: None,
        scopes: ["admin:all".to_string()].into_iter().collect(),
        project_allowlist: HashSet::new(),
        external: json!({}),
    };
    let mut prepared = Vec::with_capacity(items.len());
    for issue in &items {
        prepared.push(prepare_create_issue_input(state, &system, issue).await?);
    }
    let mut created = 0;
    let mut tx = state.pool.begin().await?;
    for (issue, prepared) in items.into_iter().zip(prepared.iter()) {
        create_issue_tx(state, &system, issue, prepared, &mut tx).await?;
        created += 1;
    }
    record_event_tx(
        &mut tx,
        workspace_id,
        None,
        "import",
        "run",
        None,
        &system.actor_id,
        "import.completed",
        json!({"created": created}),
        Some(&system.request_id),
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(json!({"created": created}))
}

fn parse_import_file(file: &Path) -> Result<Vec<CreateIssueInput>> {
    let text = fs::read_to_string(file)?;
    match file.extension().and_then(|ext| ext.to_str()) {
        Some("csv") => parse_csv_issues(&text),
        Some("jsonl") => text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).with_context(|| "invalid JSONL issue row"))
            .collect(),
        _ => Err(anyhow!(
            "unsupported import file extension; use .csv or .jsonl"
        )),
    }
}

fn parse_csv_issues(text: &str) -> Result<Vec<CreateIssueInput>> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let headers = reader
        .headers()
        .with_context(|| "CSV header is required")?
        .clone();
    let mut issues = Vec::new();
    for record in reader.records() {
        let record = record?;
        let mut row: BTreeMap<String, String> = BTreeMap::new();
        for (header, value) in headers.iter().zip(record.iter()) {
            row.insert(header.to_string(), value.to_string());
        }
        let title = row
            .get("title")
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| anyhow!("CSV title field is required"))?
            .to_string();
        let labels = row
            .get("labels")
            .map(|value| {
                value
                    .split([';', ','])
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        issues.push(CreateIssueInput {
            project: row.get("project").filter(|v| !v.is_empty()).cloned(),
            title,
            body: row.get("body").cloned().unwrap_or_default(),
            priority: row.get("priority").filter(|v| !v.is_empty()).cloned(),
            labels,
            assignee: row.get("assignee").filter(|v| !v.is_empty()).cloned(),
            metadata: json!({}),
            external: csv_external(&row),
        });
    }
    Ok(issues)
}

fn csv_external(row: &BTreeMap<String, String>) -> Value {
    let mut external = Map::new();
    for (field, key) in [
        ("external.run_id", "run_id"),
        ("external.trace_id", "trace_id"),
        ("external.pr_number", "pr_number"),
        ("external.pr_url", "pr_url"),
    ] {
        if let Some(value) = row.get(field).filter(|value| !value.is_empty()) {
            external.insert(key.to_string(), json!(value));
        }
    }
    Value::Object(external)
}

async fn export_manifest(
    state: &AppState,
    workspace_id: &str,
    project_allowlist: &HashSet<String>,
) -> Result<Value> {
    let workspace_name = get_workspace_name(&state.pool, workspace_id).await?;
    let project_filter = |qb: &mut QueryBuilder<'_, Sqlite>| {
        if !project_allowlist.is_empty() {
            qb.push(" AND p.key IN (");
            let mut separated = qb.separated(", ");
            for project in project_allowlist {
                separated.push_bind(project.clone());
            }
            separated.push_unseparated(")");
        }
    };

    let mut issues_qb: QueryBuilder<'_, Sqlite> = QueryBuilder::new(
        "SELECT COUNT(*) FROM issues i JOIN projects p ON p.project_id = i.project_id WHERE p.workspace_id = ",
    );
    issues_qb.push_bind(workspace_id);
    project_filter(&mut issues_qb);
    let issues: i64 = issues_qb
        .build_query_scalar()
        .fetch_one(&state.pool)
        .await?;

    let mut comments_qb: QueryBuilder<'_, Sqlite> = QueryBuilder::new(
        "SELECT COUNT(*) FROM comments c JOIN issues i ON i.issue_id = c.issue_id JOIN projects p ON p.project_id = i.project_id WHERE p.workspace_id = ",
    );
    comments_qb.push_bind(workspace_id);
    project_filter(&mut comments_qb);
    let comments: i64 = comments_qb
        .build_query_scalar()
        .fetch_one(&state.pool)
        .await?;

    let mut events_qb: QueryBuilder<'_, Sqlite> = QueryBuilder::new(
        "SELECT COUNT(*) FROM events e LEFT JOIN projects p ON p.project_id = e.project_id WHERE e.workspace_id = ",
    );
    events_qb.push_bind(workspace_id);
    if !project_allowlist.is_empty() {
        events_qb.push(" AND p.key IN (");
        let mut separated = events_qb.separated(", ");
        for project in project_allowlist {
            separated.push_bind(project.clone());
        }
        separated.push_unseparated(")");
    }
    let events: i64 = events_qb
        .build_query_scalar()
        .fetch_one(&state.pool)
        .await?;
    Ok(json!({
        "format": "issue-tracker.issuepack",
        "version": "0.1",
        "exported_at": now()?,
        "workspace": {"id": workspace_id, "name": workspace_name},
        "counts": {"issues": issues, "comments": comments, "events": events}
    }))
}

async fn export_issuepack(state: &AppState, output: &Path, workspace_id: &str) -> Result<Value> {
    let project_allowlist = HashSet::new();
    let manifest = export_manifest(state, workspace_id, &project_allowlist).await?;
    fs::create_dir_all(output)?;
    fs::write(
        output.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    fs::write(
        output.join("config.toml"),
        toml::to_string_pretty(&*state.config)?,
    )?;
    export_table_jsonl(
        &state.pool,
        "actors",
        &output.join("actors.jsonl"),
        workspace_id,
    )
    .await?;
    export_table_jsonl(
        &state.pool,
        "projects",
        &output.join("projects.jsonl"),
        workspace_id,
    )
    .await?;
    export_table_jsonl(
        &state.pool,
        "issues",
        &output.join("issues.jsonl"),
        workspace_id,
    )
    .await?;
    export_table_jsonl(
        &state.pool,
        "comments",
        &output.join("comments.jsonl"),
        workspace_id,
    )
    .await?;
    export_table_jsonl(
        &state.pool,
        "labels",
        &output.join("labels.jsonl"),
        workspace_id,
    )
    .await?;
    export_table_jsonl(
        &state.pool,
        "issue_labels",
        &output.join("issue_labels.jsonl"),
        workspace_id,
    )
    .await?;
    export_table_jsonl(
        &state.pool,
        "issue_links",
        &output.join("issue_links.jsonl"),
        workspace_id,
    )
    .await?;
    export_table_jsonl(
        &state.pool,
        "events",
        &output.join("events.jsonl"),
        workspace_id,
    )
    .await?;
    record_system_event(
        state,
        workspace_id,
        "export.completed",
        "export",
        "issuepack",
        manifest.clone(),
    )
    .await?;
    Ok(json!({"output": output, "manifest": manifest}))
}

async fn export_table_jsonl(
    pool: &SqlitePool,
    table: &str,
    output: &Path,
    workspace_id: &str,
) -> Result<()> {
    let columns = match table {
        "actors" => [
            "actor_id",
            "workspace_id",
            "kind",
            "handle",
            "display_name",
            "status",
            "created_at",
            "updated_at",
            "metadata_json",
        ]
        .as_slice(),
        "projects" => [
            "project_id",
            "workspace_id",
            "key",
            "name",
            "status",
            "next_issue_number",
            "created_at",
            "updated_at",
            "metadata_json",
        ]
        .as_slice(),
        "issues" => [
            "issue_id",
            "project_id",
            "number",
            "key",
            "title",
            "body",
            "status",
            "priority",
            "assignee_user_id",
            "reporter_actor_id",
            "created_at",
            "updated_at",
            "closed_at",
            "archived_at",
            "metadata_json",
            "external_json",
        ]
        .as_slice(),
        "comments" => [
            "comment_id",
            "issue_id",
            "author_actor_id",
            "body",
            "created_at",
            "updated_at",
            "archived_at",
            "metadata_json",
            "external_json",
        ]
        .as_slice(),
        "labels" => [
            "label_id",
            "workspace_id",
            "name",
            "color",
            "description",
            "created_at",
            "updated_at",
            "metadata_json",
        ]
        .as_slice(),
        "issue_labels" => ["issue_id", "label_id", "created_at", "created_by_actor_id"].as_slice(),
        "issue_links" => [
            "link_id",
            "source_issue_id",
            "target_issue_id",
            "link_type",
            "created_at",
            "created_by_actor_id",
            "metadata_json",
        ]
        .as_slice(),
        "events" => [
            "event_id",
            "workspace_id",
            "project_id",
            "entity_type",
            "entity_id",
            "issue_id",
            "actor_id",
            "action",
            "payload_json",
            "created_at",
            "request_id",
            "external_json",
        ]
        .as_slice(),
        _ => return Err(anyhow!("unsupported export table")),
    };
    let column_prefix = match table {
        "actors" | "projects" | "labels" | "events" => table,
        "issues" => "i",
        "comments" => "c",
        "issue_labels" | "issue_links" => "il",
        _ => return Err(anyhow!("unsupported export table")),
    };
    let select_columns = columns
        .iter()
        .map(|column| format!("CAST({column_prefix}.{column} AS TEXT) AS {column}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = match table {
        "actors" | "projects" | "labels" | "events" => {
            format!("SELECT {select_columns} FROM {table} WHERE workspace_id = ?1 ORDER BY 1")
        }
        "issues" => format!(
            "SELECT {select_columns} FROM issues i JOIN projects p ON p.project_id = i.project_id WHERE p.workspace_id = ?1 ORDER BY 1"
        ),
        "comments" => format!(
            "SELECT {select_columns} FROM comments c JOIN issues i ON i.issue_id = c.issue_id JOIN projects p ON p.project_id = i.project_id WHERE p.workspace_id = ?1 ORDER BY 1"
        ),
        "issue_labels" => format!(
            "SELECT {select_columns} FROM issue_labels il JOIN labels l ON l.label_id = il.label_id WHERE l.workspace_id = ?1 ORDER BY 1"
        ),
        "issue_links" => format!(
            "SELECT {select_columns} FROM issue_links il JOIN issues i ON i.issue_id = il.source_issue_id JOIN projects p ON p.project_id = i.project_id WHERE p.workspace_id = ?1 ORDER BY 1"
        ),
        _ => return Err(anyhow!("unsupported export table")),
    };
    let rows = sqlx::query(&sql).bind(workspace_id).fetch_all(pool).await?;
    let mut file = fs::File::create(output)?;
    for row in rows {
        let mut item = Map::new();
        for column in columns {
            let value: Option<String> = row.try_get(*column)?;
            item.insert(
                (*column).to_string(),
                value.map(Value::String).unwrap_or(Value::Null),
            );
        }
        writeln!(file, "{}", serde_json::to_string(&Value::Object(item))?)?;
    }
    Ok(())
}

async fn export_jsonl(state: &AppState, output: &Path, workspace_id: &str) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT i.key, i.title, i.body, i.status, i.priority, i.external_json FROM issues i JOIN projects p ON p.project_id = i.project_id WHERE p.workspace_id = ?1 ORDER BY i.key",
    )
    .bind(workspace_id)
    .fetch_all(&state.pool)
    .await?;
    let mut file = fs::File::create(output)?;
    for row in rows {
        let item = json!({
            "key": row.try_get::<String, _>("key")?,
            "title": row.try_get::<String, _>("title")?,
            "body": row.try_get::<String, _>("body")?,
            "status": row.try_get::<String, _>("status")?,
            "priority": row.try_get::<Option<String>, _>("priority")?,
            "external": parse_json::<Value>(row.try_get::<String, _>("external_json")?)?,
        });
        writeln!(file, "{}", serde_json::to_string(&item)?)?;
    }
    record_system_event(
        state,
        workspace_id,
        "export.completed",
        "export",
        "jsonl",
        json!({"output": output}),
    )
    .await?;
    Ok(json!({"output": output}))
}
