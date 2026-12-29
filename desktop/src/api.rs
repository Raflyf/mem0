use crate::config::Config;
use crate::model::*;
use chrono::Local;
use serde::de::DeserializeOwned;
use std::time::{Duration, Instant};

const MAX_MEMORY_PAGES: u32 = 100;
const MEMORY_PAGE_SIZE: u32 = 1000;
const MAX_ENTITY_PAGES: u32 = 40;
const ENTITY_PAGE_SIZE: u32 = 500;
const REQUEST_LIMIT: u32 = 200;

#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
}

struct Client {
    base: String,
    key: String,
    agent: ureq::Agent,
}

impl Client {
    fn new(base: &str, key: &str) -> Self {
        Self::new_with_timeout(base, key, Duration::from_secs(15))
    }

    fn new_with_timeout(base: &str, key: &str, timeout: Duration) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(4))
            .timeout(timeout)
            .build();
        Self {
            base: base.trim_end_matches('/').to_string(),
            key: key.trim().to_string(),
            agent,
        }
    }

    fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, ApiError> {
        let url = format!("{}{}", self.base, path);
        let mut req = self.agent.get(&url).set("Accept", "application/json").set(
            "User-Agent",
            concat!("mem0-monitor/", env!("CARGO_PKG_VERSION")),
        );
        if !self.key.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", self.key));
        }
        let resp = req.call().map_err(|err| match err {
            ureq::Error::Status(code, response) => {
                let body = response.into_string().unwrap_or_default();
                ApiError {
                    status: code,
                    message: extract_detail(&body),
                }
            }
            ureq::Error::Transport(transport) => ApiError {
                status: 0,
                message: transport.to_string(),
            },
        })?;
        let body = resp.into_string().map_err(|err| ApiError {
            status: 0,
            message: format!("Failed reading {path}: {err}"),
        })?;
        serde_json::from_str::<T>(&body).map_err(|err| ApiError {
            status: 0,
            message: format!("Invalid JSON from {path}: {err}"),
        })
    }

    fn post(&self, path: &str, body: &serde_json::Value) -> Result<String, ApiError> {
        self.send_json("POST", path, body)
    }

    fn put(&self, path: &str, body: &serde_json::Value) -> Result<String, ApiError> {
        self.send_json("PUT", path, body)
    }

    fn delete(&self, path: &str) -> Result<String, ApiError> {
        let url = format!("{}{}", self.base, path);
        let mut req = self
            .agent
            .request("DELETE", &url)
            .set("Accept", "application/json")
            .set(
                "User-Agent",
                concat!("mem0-monitor/", env!("CARGO_PKG_VERSION")),
            );
        if !self.key.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", self.key));
        }
        let resp = req.call().map_err(|err| match err {
            ureq::Error::Status(code, response) => ApiError {
                status: code,
                message: extract_detail(&response.into_string().unwrap_or_default()),
            },
            ureq::Error::Transport(t) => ApiError {
                status: 0,
                message: t.to_string(),
            },
        })?;
        resp.into_string().map_err(|err| ApiError {
            status: 0,
            message: format!("Failed reading {path}: {err}"),
        })
    }

    fn send_json(&self, method: &str, path: &str, body: &serde_json::Value) -> Result<String, ApiError> {
        let url = format!("{}{}", self.base, path);
        let mut req = self
            .agent
            .request(method, &url)
            .set("Accept", "application/json")
            .set("Content-Type", "application/json")
            .set(
                "User-Agent",
                concat!("mem0-monitor/", env!("CARGO_PKG_VERSION")),
            );
        if !self.key.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", self.key));
        }
        let resp = req.send_string(&body.to_string()).map_err(|err| match err {
            ureq::Error::Status(code, response) => {
                let body = response.into_string().unwrap_or_default();
                ApiError {
                    status: code,
                    message: extract_detail(&body),
                }
            }
            ureq::Error::Transport(transport) => ApiError {
                status: 0,
                message: transport.to_string(),
            },
        })?;
        resp.into_string().map_err(|err| ApiError {
            status: 0,
            message: format!("Failed reading {path}: {err}"),
        })
    }
}

fn encode_path_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn extract_detail(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(detail) = value.get("detail") {
            if let Some(text) = detail.as_str() {
                return text.chars().take(180).collect();
            }
            return detail.to_string().chars().take(180).collect();
        }
    }
    let clean = body.trim();
    if clean.is_empty() {
        return "request failed".to_string();
    }
    let lower = clean.to_ascii_lowercase();
    if lower.starts_with("<!doctype") || lower.starts_with("<html") || lower.contains("<body") {
        return "upstream returned an HTML error page".to_string();
    }
    clean.chars().take(180).collect()
}

pub fn valid_url(url: &str) -> bool {
    let s = url.trim();
    if s.contains(char::is_whitespace) || s.contains('?') || s.contains('#') {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    !host.is_empty() && !host.starts_with(':')
}

fn fetch_vps(cfg: &Config) -> (Option<VpsMachine>, Option<String>) {
    let key = cfg.instabox_api_key.trim();
    let machine_id = cfg.instabox_machine_id.trim();
    if key.is_empty() && machine_id.is_empty() {
        return (None, None);
    }
    if key.is_empty() {
        return (
            None,
            Some("VPS telemetry disabled: InstaBox API key is missing.".to_string()),
        );
    }
    if machine_id.is_empty() {
        return (
            None,
            Some("VPS telemetry disabled: Machine ID is missing.".to_string()),
        );
    }
    let base = {
        let raw = cfg.instabox_api_base.trim().trim_end_matches('/');
        if raw.is_empty() {
            "https://api.instabox.sh"
        } else {
            raw
        }
    };
    if !valid_url(base) {
        return (
            None,
            Some("InstaBox API base must start with http:// or https://".to_string()),
        );
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout(Duration::from_secs(10))
        .build();
    let encoded_machine = encode_path_segment(machine_id);
    let url = format!("{base}/v1/machines/{encoded_machine}");
    let resp = agent
        .get(&url)
        .set("Accept", "application/json")
        .set("X-API-Key", key)
        .call();
    match resp {
        Ok(response) => match response
            .into_string()
            .map_err(|err| err.to_string())
            .and_then(|body| {
                serde_json::from_str::<serde_json::Value>(&body).map_err(|err| err.to_string())
            }) {
            Ok(value) => {
                let node = value
                    .get("machine")
                    .cloned()
                    .or_else(|| value.get("data").cloned())
                    .unwrap_or(value);
                match serde_json::from_value::<VpsMachine>(node) {
                    Ok(machine) => (Some(machine), None),
                    Err(err) => (None, Some(format!("InstaBox response parse error: {err}"))),
                }
            }
            Err(err) => (None, Some(format!("InstaBox invalid JSON: {err}"))),
        },
        Err(ureq::Error::Status(code, response)) => {
            let body = response.into_string().unwrap_or_default();
            (
                None,
                Some(format!(
                    "InstaBox HTTP {code}: {}",
                    extract_detail(&body).chars().take(140).collect::<String>()
                )),
            )
        }
        Err(ureq::Error::Transport(transport)) => {
            (None, Some(format!("InstaBox unreachable: {transport}")))
        }
    }
}

fn fetch_entities(client: &Client, errors: &mut Vec<String>) -> Vec<Entity> {
    let mut all = Vec::new();
    let mut page = 1u64;
    for _ in 0..MAX_ENTITY_PAGES {
        let path = format!("/v1/entities/?page={page}&page_size={ENTITY_PAGE_SIZE}");
        match client.get_json::<EntityPage>(&path) {
            Ok(p) => {
                let count = p.results.len();
                all.extend(p.results);
                match p.next {
                    Some(next) if next > page && count > 0 => page = next,
                    _ => break,
                }
            }
            Err(err) => {
                errors.push(format!("Entities: {}", err.message));
                break;
            }
        }
    }
    all
}

fn fetch_memories(client: &Client, errors: &mut Vec<String>) -> (Vec<Memory>, Option<u64>) {
    let mut all = Vec::new();
    let mut total = None;
    let mut page = 1u64;
    for _ in 0..MAX_MEMORY_PAGES {
        let path = format!("/v1/memories/?page={page}&page_size={MEMORY_PAGE_SIZE}");
        match client.get_json::<MemoryPage>(&path) {
            Ok(p) => {
                if let Some(t) = p.total {
                    total = Some(t);
                }
                let count = p.results.len();
                all.extend(p.results);
                let done_by_total = total.is_some_and(|t| all.len() as u64 >= t);
                if done_by_total || count == 0 {
                    break;
                }
                match p.next {
                    Some(next) if next > page => page = next,
                    _ => break,
                }
            }
            Err(err) => {
                errors.push(format!("Memories: {}", err.message));
                break;
            }
        }
    }
    (all, total)
}

/// Pulls one complete monitoring snapshot. Independent failures are recorded
/// in `errors` instead of aborting the whole refresh, so a down InstaBox API
/// never blanks out gateway data and vice versa.
pub fn fetch_snapshot(cfg: &Config) -> Snapshot {
    let started = Instant::now();
    let mut snap = Snapshot::default();
    let mut errors: Vec<String> = Vec::new();
    let vps_cfg = cfg.clone();
    let vps_job = std::thread::spawn(move || fetch_vps(&vps_cfg));

    let base = cfg.trimmed_gateway();
    if base.is_empty() || !valid_url(&base) {
        let (vps, vps_error) = vps_job
            .join()
            .unwrap_or_else(|_| (None, Some("VPS telemetry worker failed.".to_string())));
        snap.vps = vps;
        snap.vps_error = vps_error;
        snap.conn = Some(Conn::Offline);
        errors.push("Gateway URL is not configured.".to_string());
        snap.errors = errors;
        snap.fetched_at = Some(Local::now());
        snap.latency_ms = started.elapsed().as_millis();
        return snap;
    }

    let client = Client::new(&base, &cfg.api_key);
    let gw_started = Instant::now();
    let health = match client.get_json::<Health>("/health") {
        Ok(h) => {
            if h.upstream == Some(false) {
                errors.push("Gateway reports upstream API is degraded or offline.".to_string());
            }
            Some(h)
        }
        Err(err) => {
            if err.status == 0 {
                let (vps, vps_error) = vps_job
                    .join()
                    .unwrap_or_else(|_| (None, Some("VPS telemetry worker failed.".to_string())));
                snap.vps = vps;
                snap.vps_error = vps_error;
                snap.conn = Some(Conn::Offline);
                errors.push(format!("Gateway unreachable: {}", err.message));
                snap.errors = errors;
                snap.fetched_at = Some(Local::now());
                snap.latency_ms = started.elapsed().as_millis();
                return snap;
            }
            errors.push(format!("Health (HTTP {}): {}", err.status, err.message));
            None
        }
    };
    let health_upstream_ok = health.as_ref().and_then(|h| h.upstream).unwrap_or(false);
    snap.health = health;

    let stats = match client.get_json::<Stats>("/v1/stats/") {
        Ok(s) => {
            snap.conn = Some(Conn::Online);
            Some(s)
        }
        Err(err) if err.status == 401 || err.status == 403 => {
            snap.conn = Some(Conn::AuthError);
            errors.push(format!(
                "Authentication failed (HTTP {}). Check the API key in Settings.",
                err.status
            ));
            None
        }
        Err(err) => {
            snap.conn = Some(if health_upstream_ok {
                Conn::Online
            } else {
                Conn::Offline
            });
            errors.push(format!("Stats (HTTP {}): {}", err.status, err.message));
            None
        }
    };
    snap.gateway_latency_ms = gw_started.elapsed().as_millis();
    snap.stats = stats;

    if snap.conn == Some(Conn::Online) {
        let mem_client = Client::new_with_timeout(&base, &cfg.api_key, Duration::from_secs(30));
        let (memories, total) = fetch_memories(&mem_client, &mut errors);
        let mem_len = memories.len();
        snap.memories = memories;
        if let Some(t) = total {
            snap.memories_total = t;
        } else if let Some(s) = &snap.stats {
            snap.memories_total = s.total;
        }
        snap.memories_truncated = snap.memories_total as usize > mem_len
            && mem_len >= MAX_MEMORY_PAGES as usize * 100;

        match client.get_json::<RequestPage>(&format!("/v1/requests/?limit={REQUEST_LIMIT}")) {
            Ok(p) => snap.requests = p.results,
            Err(err) => errors.push(format!("Requests: {}", err.message)),
        }

        let entities = fetch_entities(&client, &mut errors);
        snap.entities_truncated = entities.len() >= (MAX_ENTITY_PAGES * ENTITY_PAGE_SIZE) as usize;
        snap.entities = entities;
    }

    let (vps, vps_error) = vps_job
        .join()
        .unwrap_or_else(|_| (None, Some("VPS telemetry worker failed.".to_string())));
    snap.vps = vps;
    snap.vps_error = vps_error;
    snap.errors = errors;
    snap.fetched_at = Some(Local::now());
    snap.latency_ms = started.elapsed().as_millis();
    snap
}


/// Loads the gateway intelligence extensions for the Intel tab. Read-only;
/// failures are collected per endpoint so one missing feature never blanks the
/// whole page.
pub fn fetch_intel(cfg: &Config) -> IntelSnapshot {
    let mut out = IntelSnapshot::default();
    let base = cfg.trimmed_gateway();
    if base.is_empty() || !valid_url(&base) {
        out.errors.push("Gateway URL is not configured.".to_string());
        return out;
    }
    let client = Client::new(&base, &cfg.api_key);

    match client.get_json::<ProfileResponse>("/v1/profile/?limit=12&days=30") {
        Ok(v) => out.profile = Some(v),
        Err(err) => out.errors.push(format!("Profile: {}", err.message)),
    }
    match client.get_json::<ContextResponse>("/v1/context/") {
        Ok(v) => out.context = Some(v),
        Err(err) => out.errors.push(format!("Context: {}", err.message)),
    }
    match client.get_json::<DocumentPage>("/v1/documents/?page_size=50") {
        Ok(v) => {
            out.documents_total = v.total;
            out.documents = v.results;
        }
        Err(err) => out.errors.push(format!("Documents: {}", err.message)),
    }
    match client.get_json::<RelationPage>("/v1/relations/?limit=100") {
        Ok(v) => {
            out.relations_total = v.total;
            out.relations = v.results;
        }
        Err(err) => out.errors.push(format!("Relations: {}", err.message)),
    }
    match client.get_json::<ReviewPage>("/v1/review/?status=pending&limit=100") {
        Ok(v) => {
            out.review_total = v.total;
            out.review = v.results;
        }
        Err(err) => out.errors.push(format!("Review: {}", err.message)),
    }
    match client.get_json::<DreamingStatus>("/v1/dreaming/status/") {
        Ok(v) => out.dreaming = Some(v),
        Err(err) if err.status == 403 => {}
        Err(err) => out.errors.push(format!("Dreaming: {}", err.message)),
    }
    out.fetched_at = Some(Local::now());
    out
}

/// Loads the memory graph (`/v1/graph/`) with explicit options and computes
/// its deterministic force-directed layout in the calling worker thread.
pub fn fetch_graph_with(cfg: &Config, params: &GraphParams) -> GraphData {
    let base = cfg.trimmed_gateway();
    if base.is_empty() || !valid_url(&base) {
        return GraphData {
            error: Some("Gateway URL is not configured.".to_string()),
            fetched_at: Some(Local::now()),
            ..Default::default()
        };
    }
    let limit = if params.limit == 0 {
        0
    } else {
        params.limit.clamp(10, 5000)
    };
    let timeout = if limit == 0 || limit > 500 {
        Duration::from_secs(45)
    } else {
        Duration::from_secs(15)
    };
    let client = Client::new_with_timeout(&base, &cfg.api_key, timeout);
    let path = format!(
        "/v1/graph/?limit={limit}&include_implicit={}&include_declined={}&include_superseded={}",
        params.include_implicit, params.include_declined, params.include_superseded
    );
    match client.get_json::<GraphResponse>(&path) {
        Ok(resp) => {
            let pos = crate::graph::layout(&resp.nodes, &resp.edges);
            GraphData {
                resp,
                pos,
                fetched_at: Some(Local::now()),
                error: None,
            }
        }
        Err(err) => GraphData {
            error: Some(format!("Graph: {}", err.message)),
            fetched_at: Some(Local::now()),
            ..Default::default()
        },
    }
}

/// Fast gateway ping for Settings "TEST NOW" without pulling full snapshots.
pub fn ping_gateway(cfg: &Config) -> Result<u128, String> {
    let base = cfg.trimmed_gateway();
    if base.is_empty() || !valid_url(&base) {
        return Err("Gateway URL is not configured or invalid.".to_string());
    }
    let started = Instant::now();
    let client = Client::new(&base, &cfg.api_key);
    let _: serde_json::Value = client
        .get_json("/v1/ping/")
        .map_err(|err| {
            if err.status == 401 || err.status == 403 {
                format!("Authentication failed (HTTP {}).", err.status)
            } else {
                format!("Ping failed: {}", err.message)
            }
        })?;
    Ok(started.elapsed().as_millis())
}

/// Trigger one dreaming cycle (dry-run or live suggestion creation).
pub fn run_dreaming(cfg: &Config, dry_run: bool) -> Result<serde_json::Value, String> {
    let base = cfg.trimmed_gateway();
    if base.is_empty() || !valid_url(&base) {
        return Err("Gateway URL is not configured.".to_string());
    }
    let client = Client::new(&base, &cfg.api_key);
    let body = serde_json::json!({ "dry_run": dry_run });
    let raw = client
        .post("/v1/dreaming/run/", &body)
        .map_err(|err| err.message)?;
    serde_json::from_str::<serde_json::Value>(&raw)
        .map_err(|err| format!("Invalid dreaming response: {err}"))
}

/// Save the organisation-wide memory extraction context.
pub fn put_context_org(cfg: &Config, text: &str) -> Result<(), String> {
    let base = cfg.trimmed_gateway();
    if base.is_empty() || !valid_url(&base) {
        return Err("Gateway URL is not configured.".to_string());
    }
    let client = Client::new(&base, &cfg.api_key);
    let body = serde_json::json!({ "text": text });
    client
        .put("/v1/context/org/", &body)
        .map(|_| ())
        .map_err(|err| err.message)
}

/// Approve, decline, or undo a review item.
pub fn decide_review(cfg: &Config, review_id: &str, action: &str) -> Result<(), String> {
    let base = cfg.trimmed_gateway();
    if base.is_empty() || !valid_url(&base) {
        return Err("Gateway URL is not configured.".to_string());
    }
    let client = Client::new(&base, &cfg.api_key);
    let body = serde_json::json!({ "action": action });
    let encoded_id = encode_path_segment(review_id);
    client
        .post(&format!("/v1/review/{encoded_id}/"), &body)
        .map(|_| ())
        .map_err(|err| err.message)
}

fn client_for(cfg: &Config) -> Result<Client, String> {
    let base = cfg.trimmed_gateway();
    if base.is_empty() || !valid_url(&base) {
        return Err("Gateway URL is not configured.".to_string());
    }
    Ok(Client::new(&base, &cfg.api_key))
}

pub fn fetch_keys(cfg: &Config) -> Result<Vec<AccessKeyItem>, String> {
    client_for(cfg)?
        .get_json::<AccessKeyList>("/v1/access/keys/")
        .map(|r| r.results)
        .map_err(|e| e.message)
}

pub fn create_key(
    cfg: &Config,
    name: &str,
    scopes: &[String],
    user_id: &str,
    app_id: &str,
    days: Option<u64>,
) -> Result<CreatedAccessKey, String> {
    let mut body = serde_json::json!({ "name": name.trim(), "scopes": scopes });
    if !user_id.trim().is_empty() {
        body["user_id"] = serde_json::json!(user_id.trim());
    }
    if !app_id.trim().is_empty() {
        body["app_id"] = serde_json::json!(app_id.trim());
    }
    if let Some(d) = days {
        body["expires_in_days"] = serde_json::json!(d);
    }
    let raw = client_for(cfg)?
        .post("/v1/access/keys/", &body)
        .map_err(|e| e.message)?;
    serde_json::from_str(&raw).map_err(|e| format!("Invalid key response: {e}"))
}

pub fn revoke_key(cfg: &Config, key_id: &str) -> Result<(), String> {
    let enc = encode_path_segment(key_id);
    client_for(cfg)?
        .delete(&format!("/v1/access/keys/{enc}/"))
        .map(|_| ())
        .map_err(|e| e.message)
}

pub fn fetch_audit(cfg: &Config, limit: u32) -> Result<AuditPage, String> {
    client_for(cfg)?
        .get_json::<AuditPage>(&format!("/v1/audit/?limit={limit}"))
        .map_err(|e| e.message)
}

pub fn add_memory(cfg: &Config, text: &str, user_id: &str, app_id: &str, kind: &str) -> Result<String, String> {
    let mut body = serde_json::json!({
        "messages": [{"role": "user", "content": text.trim()}],
        "user_id": if user_id.trim().is_empty() { "rafly" } else { user_id.trim() },
        "infer": false,
        "metadata": { "kind": if kind.trim().is_empty() { "project_learning" } else { kind.trim() } }
    });
    if !app_id.trim().is_empty() {
        body["app_id"] = serde_json::json!(app_id.trim());
    }
    let raw = client_for(cfg)?
        .post("/v1/memories/", &body)
        .map_err(|e| e.message)?;
    let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    Ok(parsed
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("SUCCEEDED")
        .to_string())
}

pub fn update_memory(cfg: &Config, id: &str, text: &str) -> Result<(), String> {
    let enc = encode_path_segment(id);
    client_for(cfg)?
        .put(&format!("/v1/memories/{enc}/"), &serde_json::json!({ "text": text.trim() }))
        .map(|_| ())
        .map_err(|e| e.message)
}

pub fn delete_memory(cfg: &Config, id: &str) -> Result<(), String> {
    let enc = encode_path_segment(id);
    client_for(cfg)?
        .delete(&format!("/v1/memories/{enc}/"))
        .map(|_| ())
        .map_err(|e| e.message)
}

pub fn search_memories_live(cfg: &Config, query: &str, app_id: &str) -> Result<Vec<Memory>, String> {
    let mut body = serde_json::json!({ "query": query.trim(), "top_k": 20 });
    if !app_id.trim().is_empty() {
        body["app_id"] = serde_json::json!(app_id.trim());
    }
    let raw = client_for(cfg)?
        .post("/v1/memories/search/", &body)
        .map_err(|e| e.message)?;
    let page: MemoryPage = serde_json::from_str(&raw).map_err(|e| format!("Invalid search response: {e}"))?;
    Ok(page.results)
}

pub fn fetch_memory_history(cfg: &Config, id: &str) -> Result<Vec<MemoryHistoryItem>, String> {
    let enc = encode_path_segment(id);
    let client = client_for(cfg)?;
    client
        .get_json::<Vec<MemoryHistoryItem>>(&format!("/v1/memories/{enc}/history/"))
        .map_err(|e| e.message)
}

pub fn fetch_memory_relations(cfg: &Config, id: &str) -> Result<Vec<MemoryRelationItem>, String> {
    let enc = encode_path_segment(id);
    client_for(cfg)?
        .get_json::<MemoryRelationsResp>(&format!("/v1/memories/{enc}/relations/"))
        .map(|r| r.relations)
        .map_err(|e| e.message)
}

pub fn forget_preview(cfg: &Config, query: &str, app_id: &str) -> Result<ForgetPreview, String> {
    let mut body = serde_json::json!({ "query": query.trim(), "limit": 20 });
    if !app_id.trim().is_empty() {
        body["app_id"] = serde_json::json!(app_id.trim());
    }
    let raw = client_for(cfg)?
        .post("/v1/forget/preview/", &body)
        .map_err(|e| e.message)?;
    serde_json::from_str(&raw).map_err(|e| format!("Invalid preview response: {e}"))
}

pub fn forget_execute(cfg: &Config, token: &str, ids: &[String]) -> Result<u64, String> {
    let body = serde_json::json!({ "token": token, "confirm": true, "ids": ids });
    let raw = client_for(cfg)?
        .post("/v1/forget/execute/", &body)
        .map_err(|e| e.message)?;
    let val: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    Ok(val.get("deleted").and_then(|v| v.as_u64()).unwrap_or(0))
}

pub fn fetch_memory_validity(cfg: &Config, id: &str) -> Result<MemoryValidity, String> {
    let enc = encode_path_segment(id);
    client_for(cfg)?
        .get_json::<MemoryValidity>(&format!("/v1/memories/{enc}/validity/"))
        .map_err(|e| e.message)
}

pub fn fetch_core_blocks(cfg: &Config, app_id: &str) -> Result<CoreMemoryList, String> {
    let path = if app_id.trim().is_empty() {
        "/v1/core/?user_id=rafly".to_string()
    } else {
        format!("/v1/core/?user_id=rafly&app_id={}", encode_path_segment(app_id.trim()))
    };
    client_for(cfg)?
        .get_json::<CoreMemoryList>(&path)
        .map_err(|e| e.message)
}

pub fn put_core_block(cfg: &Config, block: &str, app_id: &str, text: &str) -> Result<(), String> {
    let enc = encode_path_segment(&block.trim().to_ascii_lowercase());
    let mut body = serde_json::json!({ "user_id": "rafly", "text": text.trim() });
    if !app_id.trim().is_empty() {
        body["app_id"] = serde_json::json!(app_id.trim());
    }
    client_for(cfg)?
        .put(&format!("/v1/core/{enc}/"), &body)
        .map(|_| ())
        .map_err(|e| e.message)
}

pub fn delete_core_block(cfg: &Config, block: &str, app_id: &str) -> Result<(), String> {
    let enc = encode_path_segment(&block.trim().to_ascii_lowercase());
    let path = if app_id.trim().is_empty() {
        format!("/v1/core/{enc}/?user_id=rafly")
    } else {
        format!("/v1/core/{enc}/?user_id=rafly&app_id={}", encode_path_segment(app_id.trim()))
    };
    client_for(cfg)?
        .delete(&path)
        .map(|_| ())
        .map_err(|e| e.message)
}

pub fn fetch_reflect(cfg: &Config, app_id: &str, min_cluster: u32, limit: u32) -> Result<ReflectResponse, String> {
    let path = if app_id.trim().is_empty() {
        format!("/v1/reflect/?user_id=rafly&min_cluster={min_cluster}&limit={limit}")
    } else {
        format!(
            "/v1/reflect/?user_id=rafly&app_id={}&min_cluster={min_cluster}&limit={limit}",
            encode_path_segment(app_id.trim())
        )
    };
    client_for(cfg)?
        .get_json::<ReflectResponse>(&path)
        .map_err(|e| e.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_url_rejects_whitespace_query_and_empty_host() {
        assert!(valid_url("https://mem0.example.com"));
        assert!(valid_url("HTTPS://localhost:8000"));
        assert!(!valid_url("https://"));
        assert!(!valid_url("https://host/path?a=1"));
        assert!(!valid_url("https://bad host"));
        assert!(!valid_url("ftp://example.com"));
    }

    #[test]
    fn encode_path_segment_escapes_reserved_chars() {
        assert_eq!(encode_path_segment("rev_abc-123"), "rev_abc-123");
        assert_eq!(encode_path_segment("a/b?c#d"), "a%2Fb%3Fc%23d");
    }

    #[test]
    fn extract_detail_strips_html_error_pages() {
        assert_eq!(
            extract_detail("<html><body>502 Bad Gateway</body></html>"),
            "upstream returned an HTML error page"
        );
        assert_eq!(extract_detail(r#"{"detail":"bad key"}"#), "bad key");
    }
}
