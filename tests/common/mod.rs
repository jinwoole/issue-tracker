use assert_cmd::prelude::*;
use serde_json::Value;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub fn bin() -> Command {
    Command::cargo_bin("issue-tracker").expect("binary exists")
}

pub fn workspace_arg(root: &Path) -> String {
    root.join(".issue-tracker").display().to_string()
}

pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

pub fn spawn_server(workspace: &str, addr: &str) -> Child {
    bin()
        .args(["--state-dir", workspace, "serve", "--addr", addr])
        .env("ISSUE_TRACKER_LOG", "error")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

pub async fn wait_ready(port: u16, server: &mut Child) {
    let url = format!("http://127.0.0.1:{port}/readyz");
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if let Some(status) = server.try_wait().unwrap() {
            panic!("server exited early: {status}");
        }
        if let Ok(resp) = reqwest::get(&url).await {
            if resp.status().is_success() {
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("server did not become ready");
}

pub fn init_workspace(workspace: &str) {
    let output = bin()
        .args([
            "--state-dir",
            workspace,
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
}

pub fn create_actor(workspace: &str, handle: &str) {
    let output = bin()
        .args([
            "--state-dir",
            workspace,
            "actor",
            "create",
            "--workspace",
            "personal",
            "--kind",
            "agent",
            "--handle",
            handle,
            "--name",
            handle,
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

pub fn create_project(workspace: &str, key: &str) {
    let config_path = Path::new(workspace).join("config.toml");
    let mut config = std::fs::read_to_string(&config_path).unwrap();
    let section = format!("\n[projects.{key}]\nname = \"{key}\"\n");
    if !config.contains(&format!("[projects.{key}]")) {
        config.push_str(&section);
        std::fs::write(&config_path, config).unwrap();
    }
    let output = bin()
        .args([
            "--state-dir",
            workspace,
            "--json",
            "config",
            "apply",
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
}

pub fn disable_actor(workspace: &str, handle: &str) {
    let output = bin()
        .args([
            "--state-dir",
            workspace,
            "actor",
            "disable",
            handle,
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
}

pub fn set_actor_role(workspace: &str, handle: &str, role: &str) {
    let output = bin()
        .args([
            "--state-dir",
            workspace,
            "actor",
            "set-role",
            "--workspace",
            "personal",
            "--handle",
            handle,
            "--role",
            role,
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

pub fn create_token(workspace: &str, actor: &str, scopes: &[&str], projects: &[&str]) -> String {
    let mut args = vec![
        "--state-dir".to_string(),
        workspace.to_string(),
        "--json".to_string(),
        "token".to_string(),
        "create".to_string(),
        "--workspace".to_string(),
        "personal".to_string(),
        "--actor".to_string(),
        actor.to_string(),
        "--name".to_string(),
        "api".to_string(),
    ];
    for scope in scopes {
        args.push("--scope".to_string());
        args.push((*scope).to_string());
    }
    for project in projects {
        args.push("--project".to_string());
        args.push((*project).to_string());
    }
    let output = bin().args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string()
}
