use super::*;

pub(crate) fn token_hash(secret: &[u8], raw: &str) -> Result<String> {
    let mut mac = HmacSha256::new_from_slice(secret)?;
    mac.update(raw.as_bytes());
    Ok(format!(
        "hmac-sha256:{}",
        hex::encode(mac.finalize().into_bytes())
    ))
}

pub(crate) fn new_token() -> String {
    let mut raw = [0_u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    format!("itk_{}", URL_SAFE_NO_PAD.encode(raw))
}

pub(crate) fn parse_expires(input: Option<&str>) -> Result<Option<String>> {
    let Some(input) = input else {
        return Ok(None);
    };
    let (num, unit) = input.split_at(input.len().saturating_sub(1));
    let n: i64 = num.parse()?;
    let duration = match unit {
        "d" => Duration::days(n),
        "h" => Duration::hours(n),
        "m" => Duration::minutes(n),
        _ => return Err(anyhow!("expires-in must use d, h, or m")),
    };
    Ok(Some(
        (OffsetDateTime::now_utc() + duration).format(&Rfc3339)?,
    ))
}

pub(crate) fn now() -> Result<String> {
    Ok(OffsetDateTime::now_utc().format(&Rfc3339)?)
}

pub(crate) fn new_id() -> String {
    Ulid::new().to_string()
}

pub(crate) fn digest_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(crate) fn json_string(value: &Value) -> Result<String> {
    let s = serde_json::to_string(value)?;
    if s.len() > 64 * 1024 {
        return Err(anyhow!("JSON value exceeds 64 KiB"));
    }
    Ok(s)
}

pub(crate) fn parse_json<T: serde::de::DeserializeOwned>(raw: String) -> Result<T> {
    serde_json::from_str(&raw).with_context(|| "stored JSON value is invalid")
}

pub(crate) fn optional_actor(
    handle: Option<String>,
    display_name: Option<String>,
) -> Option<ActorLite> {
    match (handle, display_name) {
        (Some(handle), Some(display_name)) => Some(ActorLite {
            handle,
            display_name,
        }),
        _ => None,
    }
}

pub(crate) fn optional_user(
    handle: Option<String>,
    display_name: Option<String>,
) -> Option<UserLite> {
    match (handle, display_name) {
        (Some(handle), Some(display_name)) => Some(UserLite {
            handle,
            display_name,
        }),
        _ => None,
    }
}

pub(crate) fn page_params(query: &ListQuery) -> Result<(i64, i64)> {
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let offset = match query.cursor.as_deref() {
        Some(cursor) => decode_cursor(cursor)?,
        None => 0,
    };
    Ok((limit, offset))
}

pub(crate) fn trim_page(
    mut rows: Vec<SqliteRow>,
    limit: i64,
    offset: i64,
) -> (Vec<SqliteRow>, Option<String>) {
    let next_cursor = if rows.len() as i64 > limit {
        rows.truncate(limit as usize);
        Some(encode_cursor(offset + limit))
    } else {
        None
    };
    (rows, next_cursor)
}

fn encode_cursor(offset: i64) -> String {
    URL_SAFE_NO_PAD.encode(format!("offset:{offset}"))
}

fn decode_cursor(cursor: &str) -> Result<i64> {
    if cursor.parse::<i64>().is_ok() {
        return Err(anyhow!(
            "cursor must be an opaque cursor returned by the API"
        ));
    }
    let decoded = URL_SAFE_NO_PAD
        .decode(cursor)
        .map_err(|_| anyhow!("invalid cursor"))?;
    let decoded = String::from_utf8(decoded).map_err(|_| anyhow!("invalid cursor"))?;
    let offset: i64 = decoded
        .strip_prefix("offset:")
        .ok_or_else(|| anyhow!("invalid cursor"))?
        .parse()
        .map_err(|_| anyhow!("invalid cursor"))?;
    if offset < 0 {
        return Err(anyhow!("invalid cursor"));
    }
    Ok(offset)
}

pub(crate) fn validate_project_key(key: &str) -> Result<()> {
    if !(2..=16).contains(&key.len())
        || !key
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(anyhow!(
            "project key must be A-Z, 0-9, '-' and length 2..16"
        ));
    }
    Ok(())
}

pub(crate) fn validate_actor_handle(handle: &str) -> Result<()> {
    if handle.is_empty()
        || handle.len() > 64
        || !handle
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    {
        return Err(anyhow!("invalid actor handle"));
    }
    Ok(())
}

pub(crate) fn validate_label_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(anyhow!("label name must be lowercase kebab-case"));
    }
    Ok(())
}

pub(crate) fn validate_priority(state: &AppState, priority: &str) -> Result<()> {
    if state.config.priorities.contains_key(priority) {
        Ok(())
    } else {
        Err(anyhow!("invalid priority: {priority}"))
    }
}

pub(crate) fn validate_scope(scope: &str) -> Result<()> {
    const SCOPES: &[&str] = &[
        "issue:read",
        "issue:create",
        "issue:update",
        "issue:comment",
        "issue:status",
        "issue:assign",
        "issue:link",
        "issue:archive",
        "label:read",
        "label:manage",
        "project:read",
        "project:manage",
        "config:read",
        "config:write",
        "actor:read",
        "actor:manage",
        "token:manage",
        "import:run",
        "export:run",
        "event:read",
        "external:write",
        "alignment:read",
        "alignment:write",
        "admin:all",
    ];
    if SCOPES.contains(&scope) {
        Ok(())
    } else {
        Err(anyhow!("invalid scope: {scope}"))
    }
}

pub(crate) fn validate_role(role: &str) -> Result<()> {
    match role {
        "owner" | "admin" | "member" | "viewer" | "maintainer" | "contributor" | "commenter" => {
            Ok(())
        }
        _ => Err(anyhow!("invalid role: {role}")),
    }
}

pub(crate) fn validate_link_type(link_type: &str) -> Result<()> {
    match link_type {
        "blocks" | "relates_to" | "duplicate_of" | "split_from" => Ok(()),
        _ => Err(anyhow!("invalid link type: {link_type}")),
    }
}

pub(crate) fn validate_external(external: &Value) -> Result<()> {
    if let Some(obj) = external.as_object() {
        for key in ["pr_url", "url"] {
            if let Some(url) = obj.get(key).and_then(Value::as_str) {
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    return Err(anyhow!("external URL must be http or https"));
                }
            }
        }
    }
    json_string(external)?;
    Ok(())
}

pub(crate) fn anyhow_from_tracker(err: IssueTrackerError) -> anyhow::Error {
    match err {
        IssueTrackerError::Forbidden { required } => anyhow!("__forbidden__:{required}"),
        other => anyhow!(other),
    }
}

pub(crate) fn fts_query(input: &str) -> String {
    let terms = input
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
        .map(str::trim)
        .filter(|term| !term.is_empty())
        .map(|term| format!("\"{}\"*", term.replace('"', "\"\"")))
        .collect::<Vec<_>>();
    if terms.is_empty() {
        "\"\"".to_string()
    } else {
        terms.join(" ")
    }
}

pub(crate) fn is_external_bind(addr: SocketAddr) -> bool {
    !addr.ip().is_loopback()
}
