mod common;

use common::*;
use reqwest::StatusCode;
use serde_json::{json, Value};
use tempfile::TempDir;

async fn mcp_post(
    client: &reqwest::Client,
    base: &str,
    token: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = client
        .post(format!("{base}/mcp"))
        .bearer_auth(token)
        .header("Accept", "application/json, text/event-stream")
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.json::<Value>().await.unwrap();
    (status, body)
}

fn mcp_initialize(id: i64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "acceptance", "version": "0"}
        }
    })
}

fn normalize_axum_path(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if let Some(param) = segment.strip_prefix(':') {
                format!("{{{param}}}")
            } else {
                segment.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn routed_http_operations() -> Vec<(String, &'static str)> {
    let source = include_str!("../src/http.rs");
    let mut operations = Vec::new();
    let mut offset = 0;

    while let Some(relative_start) = source[offset..].find(".route(") {
        let start = offset + relative_start + ".route(".len();
        let mut depth = 1_i32;
        let mut in_string = false;
        let mut escaped = false;
        let mut end = start;

        for (index, ch) in source[start..].char_indices() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            match ch {
                '"' => in_string = true,
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = start + index;
                        break;
                    }
                }
                _ => {}
            }
        }

        let block = &source[start..end];
        let Some(first_quote) = block.find('"') else {
            offset = end + 1;
            continue;
        };
        let Some(rest) = block[first_quote + 1..].find('"') else {
            offset = end + 1;
            continue;
        };
        let path = normalize_axum_path(&block[first_quote + 1..first_quote + 1 + rest]);
        for (needle, method) in [
            ("get(", "get"),
            ("post(", "post"),
            ("put(", "put"),
            ("patch(", "patch"),
            ("delete(", "delete"),
        ] {
            if block.contains(needle)
                && !operations
                    .iter()
                    .any(|entry| entry == &(path.clone(), method))
            {
                operations.push((path.clone(), method));
            }
        }
        offset = end + 1;
    }

    operations.sort();
    operations
}

#[test]
fn source_route_parser_covers_expected_public_routes() {
    let operations = routed_http_operations();
    assert!(operations.contains(&("/healthz".to_string(), "get")));
    assert!(operations.contains(&("/readyz".to_string(), "get")));
    assert!(operations.contains(&("/openapi.json".to_string(), "get")));
    assert!(operations.contains(&("/api/v1/auth/me".to_string(), "get")));
    assert!(operations.contains(&("/api/v1/workspaces/{workspace}/issues".to_string(), "post",)));
    assert!(operations.contains(&(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/alignment".to_string(),
        "get",
    )));
    assert!(operations.contains(&(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/alignment".to_string(),
        "put",
    )));
    assert!(operations.contains(&(
        "/api/v1/workspaces/{workspace}/issues/{issue_key}/alignment/decision".to_string(),
        "post",
    )));
}

#[test]
fn cli_help_includes_descriptions_examples_and_option_details() {
    let output = bin().arg("--help").output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("Initialize a workspace on disk"));
    assert!(help.contains("Run the HTTP API and MCP server"));
    assert!(help.contains("--state-dir <STATE_DIR>"));
    assert!(!help.contains("--workspace <WORKSPACE>"));
    assert!(!help.contains("--token <TOKEN>"));
    assert!(help.contains("Examples:"));
    assert!(help.contains("issue-tracker token create --workspace personal --actor ci-bot"));

    let output = bin().args(["serve", "--help"]).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("Required when binding outside loopback"));
    assert!(help.contains("health and OpenAPI endpoints remain unauthenticated"));

    let output = bin().args(["token", "create", "--help"]).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("Create a scoped token for an actor"));
    assert!(help.contains("--workspace <TARGET_WORKSPACE>"));
    assert!(help.contains("Permission scope. Repeat this flag to add multiple scopes"));
    assert!(help.contains("Expiration duration, such as `30d`, `12h`, or `45m`"));

    let output = bin()
        .args(["import", "preview", "--help"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("Path to the JSONL or CSV import file"));

    let output = bin().args(["import", "run", "--help"]).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("Import issues from a JSONL or CSV file"));
    assert!(help.contains("Path to the JSONL or CSV import file"));

    let output = bin()
        .args(["export", "issuepack", "--help"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("Export an issuepack directory"));
    assert!(help.contains("Output directory path"));

    let output = bin().args(["actor", "list", "--help"]).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("--workspace <TARGET_WORKSPACE>"));
}

#[test]
fn cli_workspace_scoped_commands_require_and_filter_workspace() {
    let tmp = TempDir::new().unwrap();
    let state_dir = workspace_arg(tmp.path());
    init_workspace(&state_dir);

    let output = bin()
        .args([
            "--state-dir",
            &state_dir,
            "workspace",
            "create",
            "--name",
            "team",
            "--project",
            "CORE",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    for workspace in ["personal", "team"] {
        let output = bin()
            .args([
                "--state-dir",
                &state_dir,
                "--json",
                "actor",
                "create",
                "--workspace",
                workspace,
                "--kind",
                "agent",
                "--handle",
                "shared-worker",
                "--name",
                workspace,
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        let output = bin()
            .args([
                "--state-dir",
                &state_dir,
                "--json",
                "token",
                "create",
                "--workspace",
                workspace,
                "--actor",
                "shared-worker",
                "--name",
                workspace,
                "--scope",
                "issue:read",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let personal_actor: Value = serde_json::from_slice(
        &bin()
            .args([
                "--state-dir",
                &state_dir,
                "--json",
                "actor",
                "show",
                "shared-worker",
                "--workspace",
                "personal",
            ])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let team_actor: Value = serde_json::from_slice(
        &bin()
            .args([
                "--state-dir",
                &state_dir,
                "--json",
                "actor",
                "show",
                "shared-worker",
                "--workspace",
                "team",
            ])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(personal_actor["display_name"], "personal");
    assert_eq!(team_actor["display_name"], "team");

    let personal_tokens: Value = serde_json::from_slice(
        &bin()
            .args([
                "--state-dir",
                &state_dir,
                "--json",
                "token",
                "list",
                "--workspace",
                "personal",
            ])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let team_tokens: Value = serde_json::from_slice(
        &bin()
            .args([
                "--state-dir",
                &state_dir,
                "--json",
                "token",
                "list",
                "--workspace",
                "team",
            ])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(personal_tokens["items"].as_array().unwrap().len(), 1);
    assert_eq!(team_tokens["items"].as_array().unwrap().len(), 1);
    assert_eq!(personal_tokens["items"][0]["name"], "personal");
    assert_eq!(team_tokens["items"][0]["name"], "team");

    let missing_workspace = bin()
        .args(["--state-dir", &state_dir, "actor", "list"])
        .output()
        .unwrap();
    assert!(!missing_workspace.status.success());
    assert!(String::from_utf8_lossy(&missing_workspace.stderr).contains("--workspace"));
}

#[test]
fn cli_initializes_workspace_creates_actors_tokens_and_keeps_raw_tokens_out_of_db() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());

    let output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "init",
            "--name",
            "personal",
            "--project",
            "CORE",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let init: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(init["workspace"]["name"], "personal");
    assert_eq!(init["default_project"]["key"], "CORE");
    assert!(tmp.path().join(".issue-tracker/config.toml").exists());
    assert!(tmp
        .path()
        .join(".issue-tracker/issue-tracker.sqlite")
        .exists());
    assert!(tmp.path().join(".issue-tracker/secret").exists());

    let output = bin()
        .args(["--state-dir", &workspace, "--json", "health"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let health: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(health["ok"], true);

    let output = bin()
        .args(["--state-dir", &workspace, "--json", "config", "validate"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["valid"], true);

    let output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "actor",
            "create",
            "--workspace",
            "personal",
            "--kind",
            "agent",
            "--handle",
            "claude-code-worker",
            "--name",
            "Claude Code Worker",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let actor: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(actor["handle"], "claude-code-worker");
    assert_eq!(actor["kind"], "agent");

    let output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "token",
            "create",
            "--workspace",
            "personal",
            "--actor",
            "claude-code-worker",
            "--name",
            "automation",
            "--scope",
            "issue:read",
            "--scope",
            "issue:create",
            "--scope",
            "issue:comment",
            "--scope",
            "issue:status",
            "--scope",
            "external:write",
            "--project",
            "CORE",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let created: Value = serde_json::from_slice(&output.stdout).unwrap();
    let raw = created["token"].as_str().unwrap();
    assert!(raw.starts_with("itk_"));
    assert_eq!(created["actor"]["handle"], "claude-code-worker");

    let db_path = tmp.path().join(".issue-tracker/issue-tracker.sqlite");
    let conn = rusqlite::Connection::open(db_path).unwrap();
    let stored: String = conn
        .query_row("SELECT token_hash FROM tokens LIMIT 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_ne!(stored, raw);
    assert!(stored.starts_with("hmac-sha256:"));

    let token_events: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE action = 'token.created'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(token_events, 1);

    let output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "token",
            "create",
            "--workspace",
            "personal",
            "--actor",
            "system",
            "--name",
            "local-system",
            "--scope",
            "issue:read",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let system_token: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(system_token["actor"]["handle"], "system");
}

#[tokio::test]
async fn http_token_management_is_limited_to_self_and_cannot_escalate() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "worker");
    create_actor(&workspace, "other");
    create_project(&workspace, "APP");

    let worker = create_token(
        &workspace,
        "worker",
        &["token:manage", "issue:read", "issue:create"],
        &["CORE"],
    );
    let other_output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "token",
            "create",
            "--workspace",
            "personal",
            "--actor",
            "other",
            "--name",
            "other-api",
            "--scope",
            "token:manage",
            "--scope",
            "issue:read",
            "--project",
            "CORE",
        ])
        .output()
        .unwrap();
    assert!(
        other_output.status.success(),
        "{}",
        String::from_utf8_lossy(&other_output.stderr)
    );
    let other_token_id = serde_json::from_slice::<Value>(&other_output.stdout).unwrap()
        ["token_summary"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let owner_handle = std::env::var("USER").unwrap_or_else(|_| "local".to_string());
    let owner = create_token(
        &workspace,
        &owner_handle,
        &["admin:all", "token:manage"],
        &[],
    );

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    let rotated: Value = client
        .post(format!("{base}/api/v1/tokens"))
        .bearer_auth(&worker)
        .json(&json!({
            "name": "rotated",
            "scopes": ["issue:read"],
            "projects": ["CORE"]
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rotated["actor"]["handle"], "worker");
    let rotated_id = rotated["token_summary"]["id"].as_str().unwrap();

    for payload in [
        json!({"name": "too-powerful", "scopes": ["admin:all"], "projects": ["CORE"]}),
        json!({"name": "config", "scopes": ["config:write"], "projects": ["CORE"]}),
        json!({"name": "app", "scopes": ["issue:read"], "projects": ["APP"]}),
        json!({"actor": "other", "name": "other", "scopes": ["issue:read"], "projects": ["CORE"]}),
        json!({"actor": "system", "name": "system", "scopes": ["issue:read"], "projects": ["CORE"]}),
    ] {
        let response = client
            .post(format!("{base}/api/v1/tokens"))
            .bearer_auth(&worker)
            .json(&payload)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    let owner_system = client
        .post(format!("{base}/api/v1/tokens"))
        .bearer_auth(&owner)
        .json(
            &json!({"actor": "system", "name": "system", "scopes": ["issue:read"], "projects": []}),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(owner_system.status(), StatusCode::FORBIDDEN);

    let owner_other = client
        .post(format!("{base}/api/v1/tokens"))
        .bearer_auth(&owner)
        .json(&json!({"actor": "other", "name": "other", "scopes": ["issue:read"], "projects": []}))
        .send()
        .await
        .unwrap();
    assert_eq!(owner_other.status(), StatusCode::FORBIDDEN);

    let page: Value = client
        .get(format!("{base}/api/v1/tokens"))
        .bearer_auth(&worker)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(page["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|token| token["actor"]["handle"] == "worker"));

    let denied_revoke = client
        .post(format!("{base}/api/v1/tokens/{other_token_id}/revoke"))
        .bearer_auth(&worker)
        .send()
        .await
        .unwrap();
    assert_eq!(denied_revoke.status(), StatusCode::FORBIDDEN);

    let owner_page: Value = client
        .get(format!("{base}/api/v1/tokens"))
        .bearer_auth(&owner)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(owner_page["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|token| token["actor"]["handle"] == "other"));

    client
        .post(format!("{base}/api/v1/tokens/{other_token_id}/revoke"))
        .bearer_auth(&owner)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    client
        .post(format!("{base}/api/v1/tokens/{rotated_id}/revoke"))
        .bearer_auth(&worker)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn multi_workspace_routes_scope_issues_users_and_actor_memberships() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "outsider");

    let owner_handle = std::env::var("USER").unwrap_or_else(|_| "local".to_string());
    let owner = create_token(
        &workspace,
        &owner_handle,
        &[
            "admin:all",
            "project:manage",
            "actor:manage",
            "issue:read",
            "issue:create",
            "issue:assign",
        ],
        &[],
    );
    let outsider = create_token(&workspace, "outsider", &["issue:read"], &[]);

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    let created_workspace: Value = client
        .post(format!("{base}/api/v1/workspaces"))
        .bearer_auth(&owner)
        .json(&json!({"name": "team", "project": "CORE"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(created_workspace["name"], "team");

    let actor: Value = client
        .post(format!("{base}/api/v1/workspaces/team/actors"))
        .bearer_auth(&owner)
        .json(&json!({"kind": "agent", "handle": "team-worker", "display_name": "Team Worker"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(actor["user"]["handle"], "team-worker");

    let issue: Value = client
        .post(format!("{base}/api/v1/workspaces/team/issues"))
        .bearer_auth(&owner)
        .json(&json!({
            "project": "CORE",
            "title": "Team-scoped issue",
            "assignee": "team-worker"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(issue["key"], "CORE-1");
    assert_eq!(issue["assignee"]["handle"], "team-worker");
    assert_eq!(issue["reporter"]["handle"], owner_handle);

    let default_issues: Value = client
        .get(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&owner)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(default_issues["items"].as_array().unwrap().len(), 0);

    let team_issues: Value = client
        .get(format!("{base}/api/v1/workspaces/team/issues"))
        .bearer_auth(&owner)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(team_issues["items"].as_array().unwrap().len(), 1);

    let forbidden = client
        .get(format!("{base}/api/v1/workspaces/team/issues"))
        .bearer_auth(&outsider)
        .send()
        .await
        .unwrap();
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn http_issue_flow_enforces_bearer_auth_and_records_events() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());

    init_workspace(&workspace);
    create_actor(&workspace, "worker");
    create_actor(&workspace, "disabled-assignee");
    disable_actor(&workspace, "disabled-assignee");
    let output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "token",
            "create",
            "--workspace",
            "personal",
            "--actor",
            "worker",
            "--name",
            "api",
            "--scope",
            "issue:read",
            "--scope",
            "issue:create",
            "--scope",
            "issue:comment",
            "--scope",
            "issue:status",
            "--scope",
            "event:read",
            "--scope",
            "external:write",
            "--project",
            "CORE",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let token = serde_json::from_slice::<Value>(&output.stdout).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;

    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    let health: Value = client
        .get(format!("{base}/healthz"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["ok"], true);

    let ready: Value = client
        .get(format!("{base}/readyz"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ready["ready"], true);
    assert!(ready["workspace"]
        .as_str()
        .unwrap()
        .ends_with(".issue-tracker"));

    let unauth = client
        .get(format!("{base}/api/v1/workspaces/personal/issues"))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);
    let unauth_body: Value = unauth.json().await.unwrap();
    assert_eq!(unauth_body["error"]["code"], "unauthorized");

    let me: Value = client
        .get(format!("{base}/api/v1/auth/me"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(me["actor"]["handle"], "worker");
    assert_eq!(me["actor"]["status"], "active");
    assert_eq!(me["token"]["name"], "api");
    assert_eq!(me["workspace"]["default_project"], "CORE");
    assert!(me["token"].get("token_hash").is_none());

    let created: Value = client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&token)
        .json(&json!({
            "project": "CORE",
            "title": "Fix login timeout",
            "body": "Users are logged out after refresh.",
            "priority": "p1",
            "labels": ["bug"],
            "external": {"run_id": "run_01JABC"}
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(created["key"], "CORE-1");
    assert_eq!(created["status"], "open");
    assert_eq!(created["labels"], json!(["bug"]));
    assert!(created["assignee"].is_null());
    assert_eq!(created["reporter"]["handle"], "worker");

    for assignee in ["missing-assignee", "disabled-assignee"] {
        let response = client
            .post(format!("{base}/api/v1/workspaces/personal/issues"))
            .bearer_auth(&token)
            .json(&json!({
                "project": "CORE",
                "title": "Invalid assignee",
                "assignee": assignee
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["code"], "validation");
        assert_eq!(body["error"]["details"]["field"], "assignee");
    }

    let issues: Value = client
        .get(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(issues["items"].as_array().unwrap().len(), 1);

    let issue: Value = client
        .get(format!("{base}/api/v1/workspaces/personal/issues/CORE-1"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(issue["external"]["run_id"], "run_01JABC");

    let comment: Value = client
        .post(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/comments"
        ))
        .bearer_auth(&token)
        .json(&json!({"body": "I reproduced this locally."}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(comment["body"], "I reproduced this locally.");

    let status: Value = client
        .post(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/status"
        ))
        .bearer_auth(&token)
        .json(&json!({"status": "done", "reason": "fixed"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["status"], "done");
    assert!(status["closed_at"].is_string());

    let events: Value = client
        .get(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/events"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let actions: Vec<&str> = events["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["action"].as_str().unwrap())
        .collect();
    assert!(actions.contains(&"issue.created"));
    assert!(actions.contains(&"comment.created"));
    assert!(actions.contains(&"issue.status_changed"));
    assert_eq!(
        actions
            .iter()
            .filter(|action| **action == "issue.created")
            .count(),
        1
    );

    let openapi: Value = client
        .get(format!("{base}/openapi.json"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(openapi["openapi"], "3.1.0");
    assert!(openapi["paths"]["/api/v1/workspaces/{workspace}/issues"].is_object());
    assert!(openapi["paths"]["/api/v1/auth/me"].is_object());

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn authz_enforces_roles_project_allowlists_and_disabled_actors() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "limited");
    create_actor(&workspace, "disabled");
    create_project(&workspace, "APP");

    let limited = create_token(
        &workspace,
        "limited",
        &[
            "issue:read",
            "issue:create",
            "issue:comment",
            "issue:status",
            "event:read",
        ],
        &["CORE"],
    );
    let disabled = create_token(
        &workspace,
        "disabled",
        &["issue:read", "issue:create"],
        &["CORE"],
    );

    disable_actor(&workspace, "disabled");
    set_actor_role(&workspace, "limited", "viewer");

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    let role_denied = client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&limited)
        .json(&json!({"project": "CORE", "title": "Viewer cannot create"}))
        .send()
        .await
        .unwrap();
    assert_eq!(role_denied.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        role_denied.json::<Value>().await.unwrap()["error"]["code"],
        "forbidden"
    );

    let allowlist_denied = client
        .get(format!(
            "{base}/api/v1/workspaces/personal/issues?project=APP"
        ))
        .bearer_auth(&limited)
        .send()
        .await
        .unwrap();
    assert_eq!(allowlist_denied.status(), StatusCode::FORBIDDEN);

    let disabled_denied = client
        .get(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&disabled)
        .send()
        .await
        .unwrap();
    assert_eq!(disabled_denied.status(), StatusCode::FORBIDDEN);

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn event_listing_respects_project_allowlists() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "limited");
    create_project(&workspace, "APP");

    let system = create_token(
        &workspace,
        "system",
        &["issue:read", "issue:create", "event:read"],
        &[],
    );
    let limited = create_token(&workspace, "limited", &["event:read"], &["CORE"]);

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    for (project, title) in [("APP", "APP secret"), ("CORE", "CORE visible")] {
        client
            .post(format!("{base}/api/v1/workspaces/personal/issues"))
            .bearer_auth(&system)
            .json(&json!({"project": project, "title": title, "external": {"run_id": project}}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    }

    let events: Value = client
        .get(format!("{base}/api/v1/workspaces/personal/events"))
        .bearer_auth(&limited)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let items = events["items"].as_array().unwrap();
    assert!(items.iter().any(|event| event["project"] == "CORE"));
    assert!(!items.iter().any(|event| event["project"] == "APP"));
    assert!(!items
        .iter()
        .any(|event| event["external"]["run_id"] == "APP"));

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn serve_exposes_http_mcp_and_returns_json_rpc_errors() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "worker");
    create_actor(&workspace, "reader");
    create_actor(&workspace, "event-reader");
    let worker = create_token(
        &workspace,
        "worker",
        &[
            "issue:read",
            "issue:create",
            "issue:update",
            "issue:comment",
            "issue:status",
            "event:read",
            "external:write",
        ],
        &["CORE"],
    );
    let reader = create_token(&workspace, "reader", &["issue:read"], &["CORE"]);
    let event_reader = create_token(&workspace, "event-reader", &["event:read"], &["CORE"]);

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    let get = client.get(format!("{base}/mcp")).send().await.unwrap();
    assert_eq!(get.status(), StatusCode::METHOD_NOT_ALLOWED);

    let bad_origin = client
        .post(format!("{base}/mcp"))
        .bearer_auth(&worker)
        .header("Accept", "application/json, text/event-stream")
        .header("Origin", "https://evil.example")
        .json(&mcp_initialize(0))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_origin.status(), StatusCode::FORBIDDEN);

    let (status, response) = mcp_post(&client, &base, &worker, mcp_initialize(1)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"]["serverInfo"]["name"], "issue-tracker");

    let (_, response) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 2, "method": "missing", "params": {}}),
    )
    .await;
    assert_eq!(response["error"]["code"], -32601);
    assert_eq!(response["error"]["message"], "missing");

    let (_, response) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "missing.tool", "arguments": {}}}),
    )
    .await;
    assert_eq!(response["error"]["code"], -32601);
    assert_eq!(response["error"]["message"], "not found");

    let (_, response) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 13, "method": "prompts/get", "params": {"name": "triage_issue", "arguments": {}}}),
    )
    .await;
    assert_eq!(response["error"]["code"], -32602);
    assert_eq!(response["error"]["data"]["code"], "validation");
    assert_eq!(response["error"]["message"], "invalid request");

    let (_, response) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list", "params": {}}),
    )
    .await;
    let tool_names: Vec<&str> = response["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(tool_names.contains(&"actor.me"));
    assert!(tool_names.contains(&"issue.search"));
    assert!(tool_names.contains(&"issue.get"));
    assert!(tool_names.contains(&"issue.create"));
    assert!(tool_names.contains(&"issue.update"));
    assert!(tool_names.contains(&"issue.change_status"));
    assert!(tool_names.contains(&"issue.comment"));
    assert!(tool_names.contains(&"issue.set_external"));
    assert!(!tool_names.contains(&"issue.events"));
    assert!(response["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .all(|tool| tool["_meta"]["requiredScope"].is_string()));
    let required_scopes = response["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| {
            (
                tool["name"].as_str().unwrap(),
                tool["_meta"]["requiredScope"].as_str().unwrap(),
            )
        })
        .collect::<std::collections::HashMap<_, _>>();
    for (tool, scope) in [
        ("actor.me", "authenticated"),
        ("issue.search", "issue:read"),
        ("issue.get", "issue:read"),
        ("issue.create", "issue:create"),
        ("issue.update", "issue:update"),
        ("issue.change_status", "issue:status"),
        ("issue.comment", "issue:comment"),
        ("issue.set_external", "external:write"),
    ] {
        assert_eq!(required_scopes.get(tool), Some(&scope));
    }
    let create_tool = response["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "issue.create")
        .unwrap();
    let create_schema = &create_tool["inputSchema"]["properties"];
    assert_eq!(
        create_schema["priority"]["enum"],
        json!(["p0", "p1", "p2", "p3", null])
    );
    assert!(create_schema["priority"]["description"]
        .as_str()
        .unwrap()
        .contains("p3 = Low"));
    assert_eq!(create_schema["project"]["default"], json!("CORE"));

    let (_, me_tool) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 14, "method": "tools/call", "params": {"name": "actor.me", "arguments": {}}}),
    )
    .await;
    assert_eq!(
        me_tool["result"]["structuredContent"]["actor"]["handle"],
        "worker"
    );
    assert_eq!(
        me_tool["result"]["structuredContent"]["token"]["name"],
        "api"
    );
    assert!(me_tool["result"]["structuredContent"]["token"]
        .get("token_hash")
        .is_none());

    let (_, resources) = mcp_post(
        &client,
        &base,
        &reader,
        json!({"jsonrpc": "2.0", "id": 15, "method": "resources/list", "params": {}}),
    )
    .await;
    assert!(resources["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .any(|resource| resource["uri"] == "issue-tracker://me"));

    let (_, me_resource) = mcp_post(
        &client,
        &base,
        &reader,
        json!({"jsonrpc": "2.0", "id": 16, "method": "resources/read", "params": {"uri": "issue-tracker://me"}}),
    )
    .await;
    let me_text = me_resource["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    let me_resource_json: Value = serde_json::from_str(me_text).unwrap();
    assert_eq!(me_resource_json["actor"]["handle"], "reader");

    let (_, worker_templates) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 20, "method": "resources/templates/list", "params": {}}),
    )
    .await;
    assert!(worker_templates["result"]["resourceTemplates"]
        .as_array()
        .unwrap()
        .iter()
        .any(|template| template["uriTemplate"] == "issue-tracker://issue/{key}/events"));
    let (_, event_only_templates) = mcp_post(
        &client,
        &base,
        &event_reader,
        json!({"jsonrpc": "2.0", "id": 21, "method": "resources/templates/list", "params": {}}),
    )
    .await;
    assert!(!event_only_templates["result"]["resourceTemplates"]
        .as_array()
        .unwrap()
        .iter()
        .any(|template| template["uriTemplate"] == "issue-tracker://issue/{key}/events"));

    let (_, response) = mcp_post(
        &client,
        &base,
        &reader,
        json!({"jsonrpc": "2.0", "id": 5, "method": "tools/list", "params": {}}),
    )
    .await;
    let reader_tools: Vec<&str> = response["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(reader_tools.contains(&"actor.me"));
    assert!(reader_tools.contains(&"issue.search"));
    assert!(reader_tools.contains(&"issue.get"));
    assert!(!reader_tools.contains(&"issue.create"));
    assert!(!reader_tools.contains(&"issue.update"));
    assert!(!reader_tools.contains(&"issue.change_status"));
    assert!(!reader_tools.contains(&"issue.comment"));
    assert!(!reader_tools.contains(&"issue.set_external"));

    let (_, response) = mcp_post(
        &client,
        &base,
        &reader,
        json!({"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "issue.create", "arguments": {"project": "CORE", "title": "Denied"}}}),
    )
    .await;
    assert_eq!(response["error"]["data"]["code"], "forbidden");

    let denied_search: Value = client
        .get(format!(
            "{base}/api/v1/workspaces/personal/issues?project=CORE&q=Denied"
        ))
        .bearer_auth(&reader)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(denied_search["items"].as_array().unwrap().is_empty());

    let (_, created) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "issue.create", "arguments": {"project": "CORE", "title": "MCP issue", "labels": ["bug", "needs-triage"]}}}),
    )
    .await;
    assert_eq!(created["result"]["structuredContent"]["key"], "CORE-1");
    assert!(created["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("CORE-1"));

    let (_, event_denied) = mcp_post(
        &client,
        &base,
        &reader,
        json!({"jsonrpc": "2.0", "id": 19, "method": "tools/call", "params": {"name": "issue.get", "arguments": {"key": "CORE-1", "include_events": true}}}),
    )
    .await;
    assert_eq!(event_denied["error"]["data"]["code"], "forbidden");
    assert_eq!(event_denied["error"]["data"]["required"], "event:read");

    let (_, updated) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 17, "method": "tools/call", "params": {"name": "issue.update", "arguments": {"key": "CORE-1", "title": "MCP issue updated", "body": "Updated through MCP", "priority": "p1", "metadata": {"loop": "acceptance"}}}}),
    )
    .await;
    assert_eq!(
        updated["result"]["structuredContent"]["title"],
        "MCP issue updated"
    );
    assert_eq!(updated["result"]["structuredContent"]["priority"], "p1");

    let (_, external) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 18, "method": "tools/call", "params": {"name": "issue.set_external", "arguments": {"key": "CORE-1", "run_id": "run-123", "url": "https://example.invalid/run/123"}}}),
    )
    .await;
    assert_eq!(
        external["result"]["structuredContent"]["external"]["run_id"],
        "run-123"
    );

    let (_, comment) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": {"name": "issue.comment", "arguments": {"key": "CORE-1", "body": "MCP comment"}}}),
    )
    .await;
    assert_eq!(
        comment["result"]["structuredContent"]["body"],
        "MCP comment"
    );

    let (_, status) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "issue.change_status", "arguments": {"key": "CORE-1", "status": "done", "reason": "verified"}}}),
    )
    .await;
    assert_eq!(status["result"]["structuredContent"]["status"], "done");

    let (_, issue) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 10, "method": "tools/call", "params": {"name": "issue.get", "arguments": {"key": "CORE-1", "include_comments": true, "include_events": true}}}),
    )
    .await;
    assert_eq!(issue["result"]["structuredContent"]["key"], "CORE-1");
    assert_eq!(
        issue["result"]["structuredContent"]["title"],
        "MCP issue updated"
    );
    assert_eq!(
        issue["result"]["structuredContent"]["external"]["run_id"],
        "run-123"
    );
    assert_eq!(
        issue["result"]["structuredContent"]["comments"]["items"][0]["body"],
        "MCP comment"
    );
    let audit_events = issue["result"]["structuredContent"]["events"]["items"]
        .as_array()
        .unwrap();
    for action in [
        "issue.created",
        "issue.updated",
        "issue.external_updated",
        "comment.created",
        "issue.status_changed",
    ] {
        assert!(
            audit_events.iter().any(|event| event["action"] == action),
            "missing audit event {action}"
        );
    }

    let (_, search) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 11, "method": "tools/call", "params": {"name": "issue.search", "arguments": {"project": "CORE", "status": ["done", "blocked"], "labels": ["bug", "needs-triage"], "limit": 10}}}),
    )
    .await;
    assert_eq!(
        search["result"]["structuredContent"]["items"][0]["key"],
        "CORE-1"
    );

    let (_, prompt) = mcp_post(
        &client,
        &base,
        &worker,
        json!({"jsonrpc": "2.0", "id": 12, "method": "prompts/get", "params": {"name": "triage_issue", "arguments": {"issue_key": "CORE-1"}}}),
    )
    .await;
    assert!(prompt["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap()
        .contains("CORE-1"));

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn openapi_documents_real_methods_and_scopes() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;

    let openapi: Value = reqwest::get(format!("http://127.0.0.1:{port}/openapi.json"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(openapi["openapi"], "3.1.0");
    let documented_paths = openapi["paths"].as_object().unwrap();
    for (path, method) in routed_http_operations() {
        assert!(
            documented_paths
                .get(&path)
                .and_then(|methods| methods.get(method))
                .is_some(),
            "OpenAPI missing {method} {path}"
        );
    }
    assert_eq!(openapi["paths"]["/healthz"]["get"]["security"], json!([]));
    assert_eq!(openapi["paths"]["/readyz"]["get"]["security"], json!([]));
    assert_eq!(
        openapi["paths"]["/openapi.json"]["get"]["security"],
        json!([])
    );
    assert!(openapi["paths"]["/api/v1/auth/me"]["get"]
        .get("security")
        .is_none());
    assert_eq!(
        openapi["paths"]["/api/v1/workspaces/{workspace}/issues"]["post"]
            ["x-issue-tracker-required-scopes"],
        json!(["issue:create"])
    );
    assert_eq!(
        openapi["paths"]["/api/v1/workspaces/{workspace}/issues/{issue_key}/comments"]["post"]
            ["x-issue-tracker-required-scopes"],
        json!(["issue:comment"])
    );
    assert_eq!(
        openapi["paths"]["/api/v1/workspaces/{workspace}/issues/{issue_key}/alignment"]["get"]
            ["x-issue-tracker-required-scopes"],
        json!(["alignment:read"])
    );
    assert_eq!(
        openapi["paths"]["/api/v1/workspaces/{workspace}/issues/{issue_key}/alignment"]["put"]
            ["x-issue-tracker-required-scopes"],
        json!(["alignment:write"])
    );
    assert_eq!(
        openapi["paths"]["/api/v1/workspaces/{workspace}/issues/{issue_key}/alignment/decision"]
            ["post"]["x-issue-tracker-required-scopes"],
        json!(["alignment:write"])
    );
    assert!(openapi["components"]["schemas"]["Issue"].is_object());
    assert!(openapi["components"]["schemas"]["CreateIssueInput"].is_object());
    assert!(openapi["components"]["schemas"]["CreateTokenInput"].is_object());
    assert_eq!(
        openapi["components"]["schemas"]["AlignmentReview"]["required"],
        json!([
            "id",
            "issue_key",
            "status",
            "summary",
            "evidence",
            "notes",
            "submitted_by",
            "submitted_at",
            "updated_at",
            "metadata"
        ])
    );
    assert_eq!(
        openapi["components"]["schemas"]["AlignmentReview"]["properties"]["status"]["enum"],
        json!([
            "submitted",
            "approved",
            "changes_requested",
            "rejected",
            "needs_review"
        ])
    );
    assert_eq!(
        openapi["components"]["schemas"]["AlignmentSubmitInput"]["required"],
        json!(["summary"])
    );
    assert_eq!(
        openapi["components"]["schemas"]["AlignmentDecisionInput"]["required"],
        json!(["decision"])
    );
    assert_eq!(
        openapi["components"]["schemas"]["AlignmentDecisionInput"]["properties"]["decision"]
            ["enum"],
        json!(["approved", "changes_requested", "rejected", "needs_review"])
    );
    assert!(openapi["components"]["schemas"]["PaginationQuery"].is_object());
    assert!(openapi["components"]["schemas"]["ErrorResponse"].is_object());
    assert!(
        openapi["paths"]["/api/v1/workspaces/{workspace}/issues"]["post"]["requestBody"]
            .is_object()
    );
    assert!(
        openapi["paths"]["/api/v1/workspaces/{workspace}/issues"]["get"]["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|param| param["name"] == "q" && param["in"] == "query")
    );
    assert!(
        openapi["paths"]["/api/v1/workspaces/{workspace}/issues/{issue_key}"]["get"]["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|param| param["name"] == "issue_key" && param["in"] == "path")
    );
    assert!(
        openapi["paths"]["/api/v1/workspaces/{workspace}/issues"]["post"]["responses"]["200"]
            ["content"]["application/json"]["schema"]
            .is_object()
    );
    assert!(
        openapi["paths"]["/api/v1/workspaces/{workspace}/issues"]["post"]["responses"]["404"]
            .is_object()
    );

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn comment_mutations_enforce_comment_project_authorization() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "limited");
    create_project(&workspace, "APP");

    let system = create_token(
        &workspace,
        "system",
        &[
            "issue:read",
            "issue:create",
            "issue:comment",
            "issue:update",
            "event:read",
        ],
        &[],
    );
    let limited = create_token(
        &workspace,
        "limited",
        &["issue:read", "issue:comment", "event:read"],
        &["CORE"],
    );

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&system)
        .json(&json!({"project": "APP", "title": "Private APP issue"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let comment: Value = client
        .post(format!(
            "{base}/api/v1/workspaces/personal/issues/APP-1/comments"
        ))
        .bearer_auth(&system)
        .json(&json!({"body": "APP-only detail"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let comment_id = comment["id"].as_str().unwrap();

    let update = client
        .patch(format!(
            "{base}/api/v1/workspaces/personal/comments/{comment_id}"
        ))
        .bearer_auth(&limited)
        .json(&json!({"body": "cross-project edit"}))
        .send()
        .await
        .unwrap();
    assert_eq!(update.status(), StatusCode::FORBIDDEN);

    let archive = client
        .post(format!(
            "{base}/api/v1/workspaces/personal/comments/{comment_id}/archive"
        ))
        .bearer_auth(&limited)
        .send()
        .await
        .unwrap();
    assert_eq!(archive.status(), StatusCode::FORBIDDEN);

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn external_updates_require_external_scope_not_issue_update_scope() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "creator");
    create_actor(&workspace, "external");
    create_actor(&workspace, "updater");

    let creator = create_token(
        &workspace,
        "creator",
        &["issue:read", "issue:create"],
        &["CORE"],
    );
    let external = create_token(
        &workspace,
        "external",
        &["issue:read", "external:write"],
        &["CORE"],
    );
    let updater = create_token(
        &workspace,
        "updater",
        &["issue:read", "issue:update"],
        &["CORE"],
    );

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&creator)
        .json(&json!({"project": "CORE", "title": "Needs external refs"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    let denied = client
        .post(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/external"
        ))
        .bearer_auth(&updater)
        .json(&json!({"run_id": "run_denied"}))
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);

    let updated: Value = client
        .post(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/external"
        ))
        .bearer_auth(&external)
        .json(&json!({"run_id": "run_allowed"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(updated["external"]["run_id"], "run_allowed");

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn invalid_cursor_sort_and_import_payloads_fail_loudly() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "worker");
    let token = create_token(
        &workspace,
        "worker",
        &["issue:read", "issue:create", "import:run"],
        &["CORE"],
    );

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    for url in [
        format!("{base}/api/v1/workspaces/personal/issues?cursor=5"),
        format!("{base}/api/v1/workspaces/personal/issues?cursor=not-a-cursor"),
        format!("{base}/api/v1/workspaces/personal/issues?sort=surprise"),
    ] {
        let response = client.get(url).bearer_auth(&token).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    for payload in [
        json!({}),
        json!({"items": "not-array"}),
        json!({"items": []}),
    ] {
        let response = client
            .post(format!("{base}/api/v1/import/preview"))
            .bearer_auth(&token)
            .json(&payload)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    let response = client
        .post(format!("{base}/api/v1/import/run"))
        .bearer_auth(&token)
        .json(&json!({"items": [
            {"project": "CORE", "title": "Should rollback"},
            {"project": "CORE", "title": ""}
        ]}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let page: Value = client
        .get(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(page["items"].as_array().unwrap().len(), 0);

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn import_run_rolls_back_database_errors() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "worker");
    let token = create_token(
        &workspace,
        "worker",
        &["issue:read", "issue:create", "import:run"],
        &["CORE"],
    );

    let db_path = tmp.path().join(".issue-tracker/issue-tracker.sqlite");
    let conn = rusqlite::Connection::open(db_path).unwrap();
    conn.execute(
        "CREATE TRIGGER fail_import_issue BEFORE INSERT ON issues
         WHEN NEW.title = 'Boom'
         BEGIN
           SELECT RAISE(FAIL, 'boom');
         END",
        [],
    )
    .unwrap();

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    let response = client
        .post(format!("{base}/api/v1/import/run"))
        .bearer_auth(&token)
        .json(&json!({"items": [
            {"project": "CORE", "title": "Created before boom"},
            {"project": "CORE", "title": "Boom"}
        ]}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let page: Value = client
        .get(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(page["items"].as_array().unwrap().len(), 0);

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn allowlist_filtering_happens_before_pagination() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "limited");
    create_project(&workspace, "APP");

    let system = create_token(&workspace, "system", &["issue:read", "issue:create"], &[]);
    let limited = create_token(&workspace, "limited", &["issue:read"], &["CORE"]);

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&system)
        .json(&json!({"project": "APP", "title": "APP issue"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&system)
        .json(&json!({"project": "CORE", "title": "CORE issue"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    let page: Value = client
        .get(format!("{base}/api/v1/workspaces/personal/issues?limit=1"))
        .bearer_auth(&limited)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["project"], "CORE");

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn export_endpoints_respect_project_allowlists() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "limited");
    create_project(&workspace, "APP");

    let system = create_token(&workspace, "system", &["issue:create", "export:run"], &[]);
    let limited = create_token(&workspace, "limited", &["export:run"], &["CORE"]);

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    for (project, title) in [("APP", "APP export leak"), ("CORE", "CORE export allowed")] {
        client
            .post(format!("{base}/api/v1/workspaces/personal/issues"))
            .bearer_auth(&system)
            .json(&json!({"project": project, "title": title}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    }

    let issuepack: Value = client
        .post(format!("{base}/api/v1/export/issuepack"))
        .bearer_auth(&limited)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(issuepack["counts"]["issues"], 1);

    let jsonl: Value = client
        .post(format!("{base}/api/v1/export/jsonl"))
        .bearer_auth(&limited)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(jsonl["issues"], 1);

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn http_mcp_rejects_disabled_revoked_and_expired_tokens() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "disabled");
    create_actor(&workspace, "revoked");
    create_actor(&workspace, "expired");

    let disabled = create_token(
        &workspace,
        "disabled",
        &["issue:read", "config:read"],
        &["CORE"],
    );
    disable_actor(&workspace, "disabled");

    let revoked_output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "token",
            "create",
            "--workspace",
            "personal",
            "--actor",
            "revoked",
            "--name",
            "revoked",
            "--scope",
            "issue:read",
        ])
        .output()
        .unwrap();
    assert!(
        revoked_output.status.success(),
        "{}",
        String::from_utf8_lossy(&revoked_output.stderr)
    );
    let revoked_created: Value = serde_json::from_slice(&revoked_output.stdout).unwrap();
    let revoked = revoked_created["token"].as_str().unwrap().to_string();
    let revoked_id = revoked_created["token_summary"]["id"].as_str().unwrap();
    let revoke = bin()
        .args([
            "--state-dir",
            &workspace,
            "token",
            "revoke",
            revoked_id,
            "--workspace",
            "personal",
        ])
        .output()
        .unwrap();
    assert!(
        revoke.status.success(),
        "{}",
        String::from_utf8_lossy(&revoke.stderr)
    );

    let expired_output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "token",
            "create",
            "--workspace",
            "personal",
            "--actor",
            "expired",
            "--name",
            "expired",
            "--scope",
            "issue:read",
            "--expires-in=-1m",
        ])
        .output()
        .unwrap();
    assert!(
        expired_output.status.success(),
        "{}",
        String::from_utf8_lossy(&expired_output.stderr)
    );
    let expired = serde_json::from_slice::<Value>(&expired_output.stdout).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    let disabled_http: Value = client
        .get(format!("{base}/api/v1/auth/me"))
        .bearer_auth(&disabled)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(disabled_http["error"]["code"], "forbidden");
    assert_eq!(
        disabled_http["error"]["details"]["reason"],
        "actor_inactive"
    );
    assert_eq!(
        disabled_http["error"]["details"]["actor"]["handle"],
        "disabled"
    );
    assert_eq!(
        disabled_http["error"]["details"]["actor"]["status"],
        "disabled"
    );

    for token in [&revoked, &expired] {
        let response = client
            .get(format!("{base}/api/v1/auth/me"))
            .bearer_auth(token)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["code"], "unauthorized");
    }

    for (token, expected_code) in [
        (&disabled, "forbidden"),
        (&revoked, "unauthorized"),
        (&expired, "unauthorized"),
    ] {
        let response: Value = client
            .post(format!("{base}/mcp"))
            .bearer_auth(token)
            .header("Accept", "application/json, text/event-stream")
            .json(&mcp_initialize(1))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(response["error"]["data"]["code"], expected_code);
        if expected_code == "forbidden" {
            assert_eq!(response["error"]["data"]["reason"], "actor_inactive");
            assert_eq!(response["error"]["data"]["actor"]["handle"], "disabled");
            assert_eq!(response["error"]["data"]["actor"]["status"], "disabled");
        }
    }

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn search_uses_indexed_issue_content_and_labels() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "worker");
    let token = create_token(
        &workspace,
        "worker",
        &["issue:read", "issue:create", "event:read"],
        &["CORE"],
    );

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&token)
        .json(
            &json!({"project": "CORE", "title": "Plain title", "labels": ["bug", "needs-triage"]}),
        )
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    let page: Value = client
        .get(format!("{base}/api/v1/workspaces/personal/issues?q=bug"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["key"], "CORE-1");

    let page: Value = client
        .get(format!(
            "{base}/api/v1/workspaces/personal/issues?q=needs-triage"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["key"], "CORE-1");

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn duplicate_issue_link_does_not_record_phantom_event() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "worker");
    let token = create_token(
        &workspace,
        "worker",
        &["issue:read", "issue:create", "issue:link", "event:read"],
        &["CORE"],
    );

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    for title in ["Source", "Target"] {
        client
            .post(format!("{base}/api/v1/workspaces/personal/issues"))
            .bearer_auth(&token)
            .json(&json!({"project": "CORE", "title": title}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    }

    client
        .post(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/links"
        ))
        .bearer_auth(&token)
        .json(&json!({"target": "CORE-2", "link_type": "relates_to"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let duplicate = client
        .post(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/links"
        ))
        .bearer_auth(&token)
        .json(&json!({"target": "CORE-2", "link_type": "relates_to"}))
        .send()
        .await
        .unwrap();
    assert_eq!(duplicate.status(), StatusCode::CONFLICT);

    let events: Value = client
        .get(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/events"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let linked = events["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["action"] == "issue.linked")
        .count();
    assert_eq!(linked, 1);

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn missing_issue_returns_not_found() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "worker");
    let token = create_token(&workspace, "worker", &["issue:read"], &["CORE"]);

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    let response = client
        .get(format!("{base}/api/v1/workspaces/personal/issues/CORE-404"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        response.json::<Value>().await.unwrap()["error"]["code"],
        "not_found"
    );

    server.kill().ok();
    server.wait().ok();
}

#[tokio::test]
async fn concurrent_issue_create_allocates_unique_sequential_keys() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "worker");
    let token = create_token(
        &workspace,
        "worker",
        &["issue:read", "issue:create", "event:read"],
        &["CORE"],
    );

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    let mut handles = Vec::new();
    for i in 0..50 {
        let client = client.clone();
        let token = token.clone();
        let url = format!("{base}/api/v1/workspaces/personal/issues");
        handles.push(tokio::spawn(async move {
            client
                .post(url)
                .bearer_auth(token)
                .json(&json!({"project": "CORE", "title": format!("Issue {i}")}))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json::<Value>()
                .await
                .unwrap()["key"]
                .as_str()
                .unwrap()
                .to_string()
        }));
    }
    let mut keys = Vec::new();
    for handle in handles {
        keys.push(handle.await.unwrap());
    }
    keys.sort_by_key(|key| key.trim_start_matches("CORE-").parse::<usize>().unwrap());
    assert_eq!(keys.len(), 50);
    assert_eq!(keys.first().unwrap(), "CORE-1");
    assert_eq!(keys.last().unwrap(), "CORE-50");
    keys.dedup();
    assert_eq!(keys.len(), 50);

    server.kill().ok();
    server.wait().ok();
}

#[test]
fn cli_import_export_handles_jsonl_csv_and_issuepack_files() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);

    let jsonl = tmp.path().join("issues.jsonl");
    std::fs::write(
        &jsonl,
        "{\"project\":\"CORE\",\"title\":\"JSONL issue\",\"status\":\"open\",\"labels\":[\"bug\"]}\n",
    )
    .unwrap();
    let output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "import",
            "run",
            jsonl.to_str().unwrap(),
            "--workspace",
            "personal",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["created"],
        1
    );

    let csv = tmp.path().join("issues.csv");
    std::fs::write(
        &csv,
        "title,body,project,labels\n\"CSV, quoted issue\",\"Body, with comma\",CORE,feature\n",
    )
    .unwrap();
    let output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "import",
            "preview",
            csv.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["count"],
        1
    );
    let output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "import",
            "run",
            csv.to_str().unwrap(),
            "--workspace",
            "personal",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["created"],
        1
    );

    let pack = tmp.path().join("backup.tickpack");
    let output = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "export",
            "issuepack",
            "--output",
            pack.to_str().unwrap(),
            "--workspace",
            "personal",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(pack.join("manifest.json").exists());
    assert!(pack.join("issues.jsonl").exists());
    assert!(pack.join("events.jsonl").exists());
}

#[tokio::test]
async fn alignment_review_flow_enforces_scopes_self_approval_and_mcp_visibility() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());

    init_workspace(&workspace);
    create_project(&workspace, "APP");
    create_actor(&workspace, "builder");
    create_actor(&workspace, "founder");
    set_actor_role(&workspace, "builder", "member");
    set_actor_role(&workspace, "founder", "owner");

    let builder = create_token(
        &workspace,
        "builder",
        &[
            "issue:read",
            "issue:create",
            "alignment:read",
            "alignment:write",
            "event:read",
        ],
        &["CORE"],
    );
    let founder = create_token(
        &workspace,
        "founder",
        &[
            "issue:read",
            "issue:create",
            "alignment:read",
            "alignment:write",
            "event:read",
        ],
        &["CORE"],
    );
    let read_only = create_token(
        &workspace,
        "founder",
        &["issue:read", "alignment:read"],
        &["CORE"],
    );
    let no_alignment_read = create_token(&workspace, "founder", &["issue:read"], &["CORE"]);
    let app_limited = create_token(
        &workspace,
        "founder",
        &["issue:read", "alignment:read", "alignment:write"],
        &["APP"],
    );

    let port = free_port();
    let addr = format!("127.0.0.1:{port}");
    let mut server = spawn_server(&workspace, &addr);
    wait_ready(port, &mut server).await;

    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    let created: Value = client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&builder)
        .json(&json!({"project": "CORE", "title": "Review agent work"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(created["key"], "CORE-1");

    let alignment_event_count = || -> i64 {
        let conn =
            rusqlite::Connection::open(tmp.path().join(".issue-tracker/issue-tracker.sqlite"))
                .unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM events WHERE action LIKE 'alignment_review.%'",
            [],
            |row| row.get(0),
        )
        .unwrap()
    };
    let events_before_pre_submit_forbidden = alignment_event_count();

    let allowlist_denied = client
        .put(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/alignment"
        ))
        .bearer_auth(&app_limited)
        .json(&json!({"summary": "Wrong project allowlist"}))
        .send()
        .await
        .unwrap();
    assert_eq!(allowlist_denied.status(), StatusCode::FORBIDDEN);
    assert_eq!(alignment_event_count(), events_before_pre_submit_forbidden);

    let review: Value = client
        .put(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/alignment"
        ))
        .bearer_auth(&builder)
        .json(&json!({
            "summary": "Builder changed the API surface and tests.",
            "evidence": {"diff": "git diff", "tests": ["cargo test"]},
            "notes": {"policy": "no self approval", "docs": "README updated"}
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(review["status"], "submitted");
    assert_eq!(review["submitted_by"]["handle"], "builder");
    assert!(review["decided_by"].is_null());

    let read_review: Value = client
        .get(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/alignment"
        ))
        .bearer_auth(&read_only)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(read_review["issue_key"], "CORE-1");
    assert_eq!(read_review["summary"], review["summary"]);

    let missing_scope_read = client
        .get(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/alignment"
        ))
        .bearer_auth(&no_alignment_read)
        .send()
        .await
        .unwrap();
    assert_eq!(missing_scope_read.status(), StatusCode::FORBIDDEN);

    let allowlist_read_denied = client
        .get(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/alignment"
        ))
        .bearer_auth(&app_limited)
        .send()
        .await
        .unwrap();
    assert_eq!(allowlist_read_denied.status(), StatusCode::FORBIDDEN);

    let state_before_forbidden_mutations = read_review.clone();
    let events_before_forbidden_mutations = alignment_event_count();

    for (id, name, arguments) in [
        (
            31,
            "alignment.submit",
            json!({"key": "CORE-1", "summary": "read-only direct MCP submit"}),
        ),
        (
            32,
            "alignment.decide",
            json!({"key": "CORE-1", "decision": "approved", "rationale": "read-only direct MCP decide"}),
        ),
    ] {
        let (status, response) = mcp_post(
            &client,
            &base,
            &read_only,
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": {"name": name, "arguments": arguments}
            }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(response["error"]["message"], "forbidden");
        assert_eq!(response["error"]["data"]["code"], "forbidden");
        assert_eq!(response["error"]["data"]["required"], "alignment:write");
    }

    let self_decide = client
        .post(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/alignment/decision"
        ))
        .bearer_auth(&builder)
        .json(&json!({"decision": "approved", "rationale": "ship it"}))
        .send()
        .await
        .unwrap();
    assert_eq!(self_decide.status(), StatusCode::FORBIDDEN);

    let forbidden = client
        .post(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/alignment/decision"
        ))
        .bearer_auth(&read_only)
        .json(&json!({"decision": "approved", "rationale": "read-only token"}))
        .send()
        .await
        .unwrap();
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    let (_, mcp_self_decide) = mcp_post(
        &client,
        &base,
        &builder,
        json!({"jsonrpc": "2.0", "id": 33, "method": "tools/call", "params": {"name": "alignment.decide", "arguments": {"key": "CORE-1", "decision": "approved", "rationale": "self approval via MCP"}}}),
    )
    .await;
    assert_eq!(
        mcp_self_decide["error"]["data"]["required"],
        "independent alignment reviewer"
    );

    let (_, mcp_allowlist_denied) = mcp_post(
        &client,
        &base,
        &app_limited,
        json!({"jsonrpc": "2.0", "id": 34, "method": "tools/call", "params": {"name": "alignment.submit", "arguments": {"key": "CORE-1", "summary": "wrong project via MCP"}}}),
    )
    .await;
    assert_eq!(mcp_allowlist_denied["error"]["data"]["code"], "forbidden");

    let state_after_forbidden_mutations: Value = client
        .get(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/alignment"
        ))
        .bearer_auth(&read_only)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        state_after_forbidden_mutations,
        state_before_forbidden_mutations
    );
    assert_eq!(alignment_event_count(), events_before_forbidden_mutations);

    let decision: Value = client
        .post(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/alignment/decision"
        ))
        .bearer_auth(&founder)
        .json(&json!({"decision": "approved", "rationale": "Evidence matches scope."}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(decision["status"], "approved");
    assert_eq!(decision["decision"], "approved");
    assert_eq!(decision["decided_by"]["handle"], "founder");

    let issue_after_approval: Value = client
        .get(format!("{base}/api/v1/workspaces/personal/issues/CORE-1"))
        .bearer_auth(&founder)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(issue_after_approval["status"], "open");

    let updated_review: Value = client
        .put(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/alignment"
        ))
        .bearer_auth(&builder)
        .json(&json!({
            "summary": "Builder updated the evidence after approval.",
            "evidence": {"diff": "git diff --stat", "tests": ["cargo test --test acceptance alignment_review_flow_enforces_scopes_self_approval_and_mcp_visibility"]},
            "notes": {"policy": "decision must be re-reviewed"}
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(updated_review["status"], "submitted");
    assert!(updated_review["decision"].is_null());
    assert!(updated_review["rationale"].is_null());
    assert!(updated_review["decided_by"].is_null());
    assert!(updated_review["decided_at"].is_null());

    client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&builder)
        .json(&json!({"project": "CORE", "title": "MCP alignment review"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    let (_, mcp_submitted) = mcp_post(
        &client,
        &base,
        &builder,
        json!({"jsonrpc": "2.0", "id": 35, "method": "tools/call", "params": {"name": "alignment.submit", "arguments": {"key": "CORE-2", "summary": "MCP direct submit", "evidence": {"test": "mcp"}, "notes": {"lane": "acceptance"}}}}),
    )
    .await;
    assert_eq!(
        mcp_submitted["result"]["structuredContent"]["summary"],
        "MCP direct submit"
    );
    assert_eq!(
        mcp_submitted["result"]["structuredContent"]["submitted_by"]["handle"],
        "builder"
    );

    let (_, mcp_decided) = mcp_post(
        &client,
        &base,
        &founder,
        json!({"jsonrpc": "2.0", "id": 36, "method": "tools/call", "params": {"name": "alignment.decide", "arguments": {"key": "CORE-2", "decision": "changes_requested", "rationale": "MCP direct decide"}}}),
    )
    .await;
    assert_eq!(
        mcp_decided["result"]["structuredContent"]["decision"],
        "changes_requested"
    );
    assert_eq!(
        mcp_decided["result"]["structuredContent"]["decided_by"]["handle"],
        "founder"
    );

    client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&builder)
        .json(&json!({"project": "CORE", "title": "CLI alignment submit"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let cli_submit = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "alignment",
            "submit",
            "CORE-3",
            "--workspace",
            "personal",
            "--summary",
            "CLI JSON submit",
            "--evidence",
            r##"{"check":"cli"}"##,
            "--notes",
            r##"{"mode":"json"}"##,
        ])
        .output()
        .unwrap();
    assert!(
        cli_submit.status.success(),
        "{}",
        String::from_utf8_lossy(&cli_submit.stderr)
    );
    let cli_submitted: Value = serde_json::from_slice(&cli_submit.stdout).unwrap();
    assert_eq!(cli_submitted["issue_key"], "CORE-3");
    assert_eq!(cli_submitted["evidence"]["check"], "cli");

    client
        .post(format!("{base}/api/v1/workspaces/personal/issues"))
        .bearer_auth(&builder)
        .json(&json!({"project": "CORE", "title": "CLI alignment decide"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    client
        .put(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-4/alignment"
        ))
        .bearer_auth(&builder)
        .json(&json!({"summary": "Builder submitted for CLI decision"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let cli_decide = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "alignment",
            "decide",
            "CORE-4",
            "--workspace",
            "personal",
            "--decision",
            "approved",
            "--rationale",
            "CLI JSON decision",
        ])
        .output()
        .unwrap();
    assert!(
        cli_decide.status.success(),
        "{}",
        String::from_utf8_lossy(&cli_decide.stderr)
    );
    let cli_decided: Value = serde_json::from_slice(&cli_decide.stdout).unwrap();
    assert_eq!(cli_decided["decision"], "approved");
    assert_eq!(cli_decided["rationale"], "CLI JSON decision");

    let cli_get = bin()
        .args([
            "--state-dir",
            &workspace,
            "--json",
            "alignment",
            "get",
            "CORE-4",
            "--workspace",
            "personal",
        ])
        .output()
        .unwrap();
    assert!(
        cli_get.status.success(),
        "{}",
        String::from_utf8_lossy(&cli_get.stderr)
    );
    let cli_got: Value = serde_json::from_slice(&cli_get.stdout).unwrap();
    assert_eq!(cli_got["issue_key"], "CORE-4");
    assert_eq!(cli_got["status"], "approved");

    let events: Value = client
        .get(format!(
            "{base}/api/v1/workspaces/personal/issues/CORE-1/events"
        ))
        .bearer_auth(&founder)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let actions: Vec<_> = events["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["action"].as_str().unwrap().to_string())
        .collect();
    assert!(actions.contains(&"alignment_review.submitted".to_string()));
    assert!(actions.contains(&"alignment_review.decided".to_string()));
    assert!(actions.contains(&"alignment_review.updated".to_string()));
    assert_eq!(
        actions
            .iter()
            .filter(|action| action.as_str() == "alignment_review.decided")
            .count(),
        1
    );

    let (_, write_tools) = mcp_post(
        &client,
        &base,
        &founder,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}}),
    )
    .await;
    let write_tools = write_tools["result"]["tools"].as_array().unwrap();
    for (name, scope) in [
        ("alignment.get", "alignment:read"),
        ("alignment.submit", "alignment:write"),
        ("alignment.decide", "alignment:write"),
    ] {
        let tool = write_tools
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap_or_else(|| panic!("missing MCP tool {name}"));
        assert_eq!(tool["_meta"]["requiredScope"], scope);
    }
    let alignment_submit_tool = write_tools
        .iter()
        .find(|tool| tool["name"] == "alignment.submit")
        .unwrap();
    assert_eq!(
        alignment_submit_tool["inputSchema"]["required"],
        json!(["key", "summary"])
    );
    assert!(alignment_submit_tool["inputSchema"]["properties"]["evidence"].is_object());
    let alignment_decide_tool = write_tools
        .iter()
        .find(|tool| tool["name"] == "alignment.decide")
        .unwrap();
    assert_eq!(
        alignment_decide_tool["inputSchema"]["properties"]["decision"]["enum"],
        json!(["approved", "changes_requested", "rejected", "needs_review"])
    );

    let (_, tools) = mcp_post(
        &client,
        &base,
        &read_only,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
    )
    .await;
    let tool_names: Vec<_> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_string())
        .collect();
    assert!(tool_names.contains(&"alignment.get".to_string()));
    assert!(!tool_names.contains(&"alignment.submit".to_string()));
    assert!(!tool_names.contains(&"alignment.decide".to_string()));

    let (_, mcp_review) = mcp_post(
        &client,
        &base,
        &read_only,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {"name": "alignment.get", "arguments": {"key": "CORE-1"}}
        }),
    )
    .await;
    assert_eq!(
        mcp_review["result"]["structuredContent"]["status"],
        "submitted"
    );

    server.kill().ok();
    server.wait().ok();
}
