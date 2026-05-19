use anyhow::Result;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::fs;
use std::path::Path;

pub(crate) async fn connect_db(path: &Path) -> Result<SqlitePool> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(std::time::Duration::from_secs(10))
        .foreign_keys(true);
    Ok(SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(opts)
        .await?)
}

pub(crate) async fn migrate(pool: &SqlitePool) -> Result<()> {
    for statement in MIGRATIONS.split(';') {
        let statement = statement.trim();
        if !statement.is_empty() {
            sqlx::query(statement).execute(pool).await?;
        }
    }
    Ok(())
}

const MIGRATIONS: &str = r#"
CREATE TABLE IF NOT EXISTS schema_migrations (
  version INTEGER PRIMARY KEY,
  applied_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS workspaces (
  workspace_id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  default_project_id TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}'
);
CREATE TABLE IF NOT EXISTS users (
  user_id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL,
  handle TEXT NOT NULL,
  display_name TEXT NOT NULL,
  status TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  UNIQUE(workspace_id, handle),
  CHECK(status IN ('active', 'disabled')),
  FOREIGN KEY(workspace_id) REFERENCES workspaces(workspace_id)
);
CREATE TABLE IF NOT EXISTS projects (
  project_id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL,
  key TEXT NOT NULL,
  name TEXT NOT NULL,
  status TEXT NOT NULL,
  next_issue_number INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  UNIQUE(workspace_id, key),
  FOREIGN KEY(workspace_id) REFERENCES workspaces(workspace_id)
);
CREATE TABLE IF NOT EXISTS actors (
  actor_id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL,
  user_id TEXT,
  kind TEXT NOT NULL,
  handle TEXT NOT NULL,
  display_name TEXT NOT NULL,
  status TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  UNIQUE(workspace_id, handle),
  CHECK(kind IN ('human', 'agent', 'service', 'system')),
  CHECK(status IN ('active', 'disabled')),
  FOREIGN KEY(workspace_id) REFERENCES workspaces(workspace_id),
  FOREIGN KEY(user_id) REFERENCES users(user_id)
);
CREATE TABLE IF NOT EXISTS memberships (
  membership_id TEXT PRIMARY KEY,
  actor_id TEXT NOT NULL,
  workspace_id TEXT NOT NULL,
  project_id TEXT,
  role TEXT NOT NULL,
  created_at TEXT NOT NULL,
  created_by_actor_id TEXT NOT NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  UNIQUE(actor_id, workspace_id, project_id),
  CHECK(role IN ('owner', 'admin', 'member', 'viewer', 'maintainer', 'contributor', 'commenter')),
  FOREIGN KEY(actor_id) REFERENCES actors(actor_id),
  FOREIGN KEY(workspace_id) REFERENCES workspaces(workspace_id),
  FOREIGN KEY(project_id) REFERENCES projects(project_id),
  FOREIGN KEY(created_by_actor_id) REFERENCES actors(actor_id)
);
CREATE TABLE IF NOT EXISTS tokens (
  token_id TEXT PRIMARY KEY,
  actor_id TEXT NOT NULL,
  name TEXT NOT NULL,
  token_hash TEXT NOT NULL,
  scopes_json TEXT NOT NULL,
  project_allowlist_json TEXT NOT NULL DEFAULT '[]',
  created_at TEXT NOT NULL,
  expires_at TEXT,
  last_used_at TEXT,
  revoked_at TEXT,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  FOREIGN KEY(actor_id) REFERENCES actors(actor_id)
);
CREATE TABLE IF NOT EXISTS issues (
  issue_id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL,
  number INTEGER NOT NULL,
  key TEXT NOT NULL,
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL,
  priority TEXT,
  assignee_user_id TEXT,
  reporter_actor_id TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  closed_at TEXT,
  archived_at TEXT,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  external_json TEXT NOT NULL DEFAULT '{}',
  UNIQUE(project_id, number),
  UNIQUE(project_id, key),
  FOREIGN KEY(project_id) REFERENCES projects(project_id),
  FOREIGN KEY(assignee_user_id) REFERENCES users(user_id),
  FOREIGN KEY(reporter_actor_id) REFERENCES actors(actor_id)
);
CREATE TABLE IF NOT EXISTS comments (
  comment_id TEXT PRIMARY KEY,
  issue_id TEXT NOT NULL,
  author_actor_id TEXT NOT NULL,
  body TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT,
  archived_at TEXT,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  external_json TEXT NOT NULL DEFAULT '{}',
  FOREIGN KEY(issue_id) REFERENCES issues(issue_id),
  FOREIGN KEY(author_actor_id) REFERENCES actors(actor_id)
);
CREATE TABLE IF NOT EXISTS labels (
  label_id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL,
  name TEXT NOT NULL,
  color TEXT,
  description TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  UNIQUE(workspace_id, name),
  FOREIGN KEY(workspace_id) REFERENCES workspaces(workspace_id)
);
CREATE TABLE IF NOT EXISTS issue_labels (
  issue_id TEXT NOT NULL,
  label_id TEXT NOT NULL,
  created_at TEXT NOT NULL,
  created_by_actor_id TEXT NOT NULL,
  PRIMARY KEY(issue_id, label_id),
  FOREIGN KEY(issue_id) REFERENCES issues(issue_id),
  FOREIGN KEY(label_id) REFERENCES labels(label_id),
  FOREIGN KEY(created_by_actor_id) REFERENCES actors(actor_id)
);
CREATE TABLE IF NOT EXISTS issue_links (
  link_id TEXT PRIMARY KEY,
  source_issue_id TEXT NOT NULL,
  target_issue_id TEXT NOT NULL,
  link_type TEXT NOT NULL,
  created_at TEXT NOT NULL,
  created_by_actor_id TEXT NOT NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  UNIQUE(source_issue_id, target_issue_id, link_type),
  CHECK(source_issue_id != target_issue_id),
  CHECK(link_type IN ('blocks', 'relates_to', 'duplicate_of', 'split_from')),
  FOREIGN KEY(source_issue_id) REFERENCES issues(issue_id),
  FOREIGN KEY(target_issue_id) REFERENCES issues(issue_id),
  FOREIGN KEY(created_by_actor_id) REFERENCES actors(actor_id)
);
CREATE TABLE IF NOT EXISTS events (
  event_id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL,
  project_id TEXT,
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  issue_id TEXT,
  actor_id TEXT NOT NULL,
  action TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  request_id TEXT,
  external_json TEXT NOT NULL DEFAULT '{}',
  FOREIGN KEY(workspace_id) REFERENCES workspaces(workspace_id),
  FOREIGN KEY(project_id) REFERENCES projects(project_id),
  FOREIGN KEY(issue_id) REFERENCES issues(issue_id),
  FOREIGN KEY(actor_id) REFERENCES actors(actor_id)
);
CREATE TABLE IF NOT EXISTS alignment_reviews (
  review_id TEXT PRIMARY KEY,
  issue_id TEXT NOT NULL UNIQUE,
  status TEXT NOT NULL,
  summary TEXT NOT NULL,
  evidence_json TEXT NOT NULL DEFAULT '{}',
  notes_json TEXT NOT NULL DEFAULT '{}',
  decision TEXT,
  rationale TEXT,
  submitted_by_actor_id TEXT NOT NULL,
  decided_by_actor_id TEXT,
  submitted_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  decided_at TEXT,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  CHECK(status IN ('submitted', 'approved', 'changes_requested', 'rejected', 'needs_review')),
  CHECK(decision IS NULL OR decision IN ('approved', 'changes_requested', 'rejected', 'needs_review')),
  CHECK(decided_by_actor_id IS NULL OR decided_by_actor_id != submitted_by_actor_id),
  FOREIGN KEY(issue_id) REFERENCES issues(issue_id),
  FOREIGN KEY(submitted_by_actor_id) REFERENCES actors(actor_id),
  FOREIGN KEY(decided_by_actor_id) REFERENCES actors(actor_id)
);
CREATE TABLE IF NOT EXISTS config_snapshots (
  config_snapshot_id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL,
  version INTEGER NOT NULL,
  content_toml TEXT NOT NULL,
  content_hash TEXT NOT NULL,
  created_at TEXT NOT NULL,
  created_by_actor_id TEXT NOT NULL,
  UNIQUE(workspace_id, version),
  FOREIGN KEY(workspace_id) REFERENCES workspaces(workspace_id),
  FOREIGN KEY(created_by_actor_id) REFERENCES actors(actor_id)
);
CREATE INDEX IF NOT EXISTS idx_projects_workspace ON projects(workspace_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_workspaces_name ON workspaces(name);
CREATE INDEX IF NOT EXISTS idx_users_workspace_handle ON users(workspace_id, handle);
CREATE INDEX IF NOT EXISTS idx_actors_workspace_handle ON actors(workspace_id, handle);
CREATE INDEX IF NOT EXISTS idx_issues_project_status ON issues(project_id, status);
CREATE INDEX IF NOT EXISTS idx_issues_assignee_user ON issues(assignee_user_id);
CREATE INDEX IF NOT EXISTS idx_issues_reporter ON issues(reporter_actor_id);
CREATE INDEX IF NOT EXISTS idx_issues_updated_at ON issues(updated_at);
CREATE INDEX IF NOT EXISTS idx_issues_created_at ON issues(created_at);
CREATE INDEX IF NOT EXISTS idx_issues_closed_at ON issues(closed_at);
CREATE INDEX IF NOT EXISTS idx_issues_archived_at ON issues(archived_at);
CREATE INDEX IF NOT EXISTS idx_comments_issue ON comments(issue_id, created_at);
CREATE INDEX IF NOT EXISTS idx_events_issue ON events(issue_id, created_at);
CREATE INDEX IF NOT EXISTS idx_events_actor ON events(actor_id, created_at);
CREATE INDEX IF NOT EXISTS idx_events_request ON events(request_id);
CREATE INDEX IF NOT EXISTS idx_alignment_reviews_issue ON alignment_reviews(issue_id);
CREATE INDEX IF NOT EXISTS idx_alignment_reviews_submitted_by ON alignment_reviews(submitted_by_actor_id);
CREATE INDEX IF NOT EXISTS idx_issue_links_source ON issue_links(source_issue_id);
CREATE INDEX IF NOT EXISTS idx_issue_links_target ON issue_links(target_issue_id);
CREATE INDEX IF NOT EXISTS idx_tokens_actor ON tokens(actor_id);
CREATE VIRTUAL TABLE IF NOT EXISTS issue_search USING fts5(issue_id UNINDEXED, key, title, body, labels);
INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (1, datetime('now'));
"#;
