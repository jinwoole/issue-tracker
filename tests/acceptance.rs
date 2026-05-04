mod common;

use common::*;
use reqwest::StatusCode;
use serde_json::{json, Value};
use std::io::Write;
use std::process::Stdio;
use tempfile::TempDir;

#[test]
fn cli_initializes_workspace_creates_actors_tokens_and_keeps_raw_tokens_out_of_db() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());

    let output = bin()
        .args([
            "--workspace",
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
        .args(["--workspace", &workspace, "--json", "config", "validate"])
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
            "--workspace",
            &workspace,
            "--json",
            "actor",
            "create",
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
            "--workspace",
            &workspace,
            "--json",
            "token",
            "create",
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
            "--workspace",
            &workspace,
            "--json",
            "token",
            "create",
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
            "--workspace",
            &workspace,
            "--json",
            "token",
            "create",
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
async fn http_issue_flow_enforces_bearer_auth_and_records_events() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());

    init_workspace(&workspace);
    create_actor(&workspace, "worker");
    let output = bin()
        .args([
            "--workspace",
            &workspace,
            "--json",
            "token",
            "create",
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

    let unauth = client
        .get(format!("{base}/api/v1/issues"))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);
    let unauth_body: Value = unauth.json().await.unwrap();
    assert_eq!(unauth_body["error"]["code"], "unauthorized");

    let created: Value = client
        .post(format!("{base}/api/v1/issues"))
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
    assert_eq!(created["reporter"]["handle"], "worker");

    let issue: Value = client
        .get(format!("{base}/api/v1/issues/CORE-1"))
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
        .post(format!("{base}/api/v1/issues/CORE-1/comments"))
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
        .post(format!("{base}/api/v1/issues/CORE-1/status"))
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
        .get(format!("{base}/api/v1/issues/CORE-1/events"))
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
    assert!(openapi["paths"]["/api/v1/issues"].is_object());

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
        .post(format!("{base}/api/v1/issues"))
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
        .get(format!("{base}/api/v1/issues?project=APP"))
        .bearer_auth(&limited)
        .send()
        .await
        .unwrap();
    assert_eq!(allowlist_denied.status(), StatusCode::FORBIDDEN);

    let disabled_denied = client
        .get(format!("{base}/api/v1/issues"))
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
            .post(format!("{base}/api/v1/issues"))
            .bearer_auth(&system)
            .json(&json!({"project": project, "title": title, "external": {"run_id": project}}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    }

    let events: Value = client
        .get(format!("{base}/api/v1/events"))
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

#[test]
fn mcp_requires_explicit_actor_and_returns_json_rpc_errors() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);

    let output = bin()
        .args(["--workspace", &workspace, "mcp", "--stdio"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MCP actor is required"));

    let mut child = bin()
        .args([
            "--workspace",
            &workspace,
            "mcp",
            "--stdio",
            "--actor",
            "system",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"missing\",\"params\":{{}}}}"
        )
        .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 1);
    assert_eq!(response["error"]["code"], -32601);
    assert!(response.get("result").is_none());

    let mut child = bin()
        .args([
            "--workspace",
            &workspace,
            "mcp",
            "--stdio",
            "--actor",
            "system",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            "{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{{\"name\":\"missing.tool\",\"arguments\":{{}}}}}}"
        )
        .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["id"], 2);
    assert_eq!(response["error"]["code"], -32601);
    assert!(response.get("result").is_none());

    let mut child = bin()
        .args([
            "--workspace",
            &workspace,
            "mcp",
            "--stdio",
            "--actor",
            "system",
            "--scope",
            "issue:read",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            "{{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/list\",\"params\":{{}}}}"
        )
        .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["id"], 3);
    assert!(response["result"]["tools"][0]["inputSchema"].is_object());

    let mut child = bin()
        .args([
            "--workspace",
            &workspace,
            "mcp",
            "--stdio",
            "--actor",
            "system",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            "{{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"prompts/get\",\"params\":{{\"name\":\"triage_issue\",\"arguments\":{{\"issue_key\":\"CORE-1\"}}}}}}"
        )
        .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["id"], 4);
    assert_eq!(response["result"]["messages"][0]["role"], "user");
    assert!(response["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap()
        .contains("CORE-1"));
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
    assert_eq!(
        openapi["paths"]["/api/v1/issues"]["post"]["x-issue-tracker-required-scopes"],
        json!(["issue:create"])
    );
    assert_eq!(
        openapi["paths"]["/api/v1/issues/{issue_key}/comments"]["post"]
            ["x-issue-tracker-required-scopes"],
        json!(["issue:comment"])
    );
    assert!(openapi["components"]["schemas"]["Issue"].is_object());
    assert!(openapi["components"]["schemas"]["CreateIssueInput"].is_object());
    assert!(openapi["components"]["schemas"]["CreateTokenInput"].is_object());
    assert!(openapi["components"]["schemas"]["PaginationQuery"].is_object());
    assert!(openapi["components"]["schemas"]["ErrorResponse"].is_object());
    assert!(openapi["paths"]["/api/v1/issues"]["post"]["requestBody"].is_object());
    assert!(openapi["paths"]["/api/v1/issues"]["get"]["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .any(|param| param["name"] == "q" && param["in"] == "query"));
    assert!(
        openapi["paths"]["/api/v1/issues/{issue_key}"]["get"]["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|param| param["name"] == "issue_key" && param["in"] == "path")
    );
    assert!(
        openapi["paths"]["/api/v1/issues"]["post"]["responses"]["200"]["content"]
            ["application/json"]["schema"]
            .is_object()
    );
    assert!(openapi["paths"]["/api/v1/issues"]["post"]["responses"]["404"].is_object());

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
        .post(format!("{base}/api/v1/issues"))
        .bearer_auth(&system)
        .json(&json!({"project": "APP", "title": "Private APP issue"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let comment: Value = client
        .post(format!("{base}/api/v1/issues/APP-1/comments"))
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
        .patch(format!("{base}/api/v1/comments/{comment_id}"))
        .bearer_auth(&limited)
        .json(&json!({"body": "cross-project edit"}))
        .send()
        .await
        .unwrap();
    assert_eq!(update.status(), StatusCode::FORBIDDEN);

    let archive = client
        .post(format!("{base}/api/v1/comments/{comment_id}/archive"))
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
        .post(format!("{base}/api/v1/issues"))
        .bearer_auth(&creator)
        .json(&json!({"project": "CORE", "title": "Needs external refs"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    let denied = client
        .post(format!("{base}/api/v1/issues/CORE-1/external"))
        .bearer_auth(&updater)
        .json(&json!({"run_id": "run_denied"}))
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);

    let updated: Value = client
        .post(format!("{base}/api/v1/issues/CORE-1/external"))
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
        format!("{base}/api/v1/issues?cursor=5"),
        format!("{base}/api/v1/issues?cursor=not-a-cursor"),
        format!("{base}/api/v1/issues?sort=surprise"),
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
        .get(format!("{base}/api/v1/issues"))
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
        .get(format!("{base}/api/v1/issues"))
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
        .post(format!("{base}/api/v1/issues"))
        .bearer_auth(&system)
        .json(&json!({"project": "APP", "title": "APP issue"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    client
        .post(format!("{base}/api/v1/issues"))
        .bearer_auth(&system)
        .json(&json!({"project": "CORE", "title": "CORE issue"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    let page: Value = client
        .get(format!("{base}/api/v1/issues?limit=1"))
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

#[test]
fn mcp_rejects_disabled_actors_and_protects_privileged_resources() {
    let tmp = TempDir::new().unwrap();
    let workspace = workspace_arg(tmp.path());
    init_workspace(&workspace);
    create_actor(&workspace, "disabled");

    disable_actor(&workspace, "disabled");

    let output = bin()
        .args([
            "--workspace",
            &workspace,
            "mcp",
            "--stdio",
            "--actor",
            "disabled",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("disabled"));

    let mut child = bin()
        .args([
            "--workspace",
            &workspace,
            "mcp",
            "--stdio",
            "--actor",
            "system",
            "--scope",
            "issue:read",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"resources/read\",\"params\":{{\"uri\":\"issue-tracker://config\"}}}}"
        )
        .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["error"]["code"], -32000);
    assert!(response["result"].is_null());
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
        .post(format!("{base}/api/v1/issues"))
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
        .get(format!("{base}/api/v1/issues?q=bug"))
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
        .get(format!("{base}/api/v1/issues?q=needs-triage"))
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
            .post(format!("{base}/api/v1/issues"))
            .bearer_auth(&token)
            .json(&json!({"project": "CORE", "title": title}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    }

    client
        .post(format!("{base}/api/v1/issues/CORE-1/links"))
        .bearer_auth(&token)
        .json(&json!({"target": "CORE-2", "link_type": "relates_to"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let duplicate = client
        .post(format!("{base}/api/v1/issues/CORE-1/links"))
        .bearer_auth(&token)
        .json(&json!({"target": "CORE-2", "link_type": "relates_to"}))
        .send()
        .await
        .unwrap();
    assert_eq!(duplicate.status(), StatusCode::CONFLICT);

    let events: Value = client
        .get(format!("{base}/api/v1/issues/CORE-1/events"))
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
        .get(format!("{base}/api/v1/issues/CORE-404"))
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
        let url = format!("{base}/api/v1/issues");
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
            "--workspace",
            &workspace,
            "--json",
            "import",
            "run",
            jsonl.to_str().unwrap(),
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
            "--workspace",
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
            "--workspace",
            &workspace,
            "--json",
            "import",
            "run",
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
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["created"],
        1
    );

    let pack = tmp.path().join("backup.tickpack");
    let output = bin()
        .args([
            "--workspace",
            &workspace,
            "--json",
            "export",
            "issuepack",
            "--output",
            pack.to_str().unwrap(),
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
