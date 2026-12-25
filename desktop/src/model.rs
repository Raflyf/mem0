use chrono::{DateTime, Local};
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Conn {
    #[default]
    Unknown,
    Online,
    AuthError,
    Offline,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ReadModelHealth {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub has_error: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct StorageHealth {
    #[serde(default)]
    pub extension_backend: Option<String>,
    #[serde(default)]
    pub database: bool,
    #[serde(default)]
    pub has_error: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct DreamingStatus {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub interval_seconds: f64,
    #[serde(default)]
    pub runs: u64,
    #[serde(default)]
    pub last_run: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub max_reviews_per_cycle: u64,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Health {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub backend: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub extensions_version: Option<String>,
    #[serde(default)]
    pub upstream: Option<bool>,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub read_model: Option<ReadModelHealth>,
    #[serde(default)]
    pub storage: Option<StorageHealth>,
    #[serde(default)]
    pub dreaming: Option<DreamingStatus>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Facet {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub count: u64,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Stats {
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub users: Vec<Facet>,
    #[serde(default)]
    pub apps: Vec<Facet>,
    #[serde(default)]
    pub agents: Vec<Facet>,
    #[serde(default)]
    pub runs: Vec<Facet>,
    #[serde(default)]
    pub latest_at: Option<String>,
    #[serde(default)]
    pub models: Vec<String>,
    #[serde(default)]
    pub embedder: Option<String>,
    #[serde(default)]
    pub embedding_dims: Option<u64>,
    #[serde(default)]
    pub collection: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub backend: Option<String>,
    #[serde(default)]
    pub documents: Option<u64>,
    #[serde(default)]
    pub chunks: Option<u64>,
    #[serde(default)]
    pub relations: Option<u64>,
    #[serde(default)]
    pub review_pending: Option<u64>,
    #[serde(default)]
    pub superseded: Option<u64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Memory {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub memory: String,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub metadata: Value,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct MemoryPage {
    #[serde(default)]
    pub results: Vec<Memory>,
    #[serde(default)]
    pub total: Option<u64>,
    #[serde(default)]
    pub next: Option<u64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RequestLog {
    #[serde(default)]
    #[allow(dead_code)]
    pub id: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub status_code: u16,
    #[serde(default)]
    pub latency_ms: f64,
    #[serde(default)]
    pub auth_type: String,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RequestPage {
    #[serde(default)]
    pub results: Vec<RequestLog>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Entity {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub total_memories: Option<u64>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct EntityPage {
    #[serde(default)]
    pub results: Vec<Entity>,
    #[serde(default)]
    pub next: Option<u64>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct VpsMachine {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(rename = "runStartedAt", default)]
    pub run_started_at: Option<String>,
    #[serde(rename = "autoSuspendAfterSeconds", default)]
    pub auto_suspend_after_seconds: Option<u64>,
    #[serde(rename = "maxRunMinutes", default)]
    pub max_run_minutes: Option<u64>,
    #[serde(rename = "cooldownUntil", default)]
    pub cooldown_until: Option<String>,
    #[serde(rename = "updatedAt", default)]
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub conn: Option<Conn>,
    pub health: Option<Health>,
    pub stats: Option<Stats>,
    pub memories: Vec<Memory>,
    pub memories_total: u64,
    pub requests: Vec<RequestLog>,
    pub entities: Vec<Entity>,
    pub vps: Option<VpsMachine>,
    pub vps_error: Option<String>,
    pub errors: Vec<String>,
    pub fetched_at: Option<DateTime<Local>>,
    pub latency_ms: u128,
    pub gateway_latency_ms: u128,
    pub memories_truncated: bool,
    pub entities_truncated: bool,
}

// ---------------------------------------------------------------------------
// Gateway intelligence extensions (profile, context, documents, relations,
// review queue). All read-only except review decisions.
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProfileItem {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub memory: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub bucket: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProfileStats {
    #[serde(default)]
    pub considered: u64,
    #[serde(rename = "static", default)]
    pub static_count: u64,
    #[serde(default)]
    pub dynamic: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProfileBody {
    #[serde(rename = "static", default)]
    pub static_items: Vec<ProfileItem>,
    #[serde(default)]
    pub dynamic: Vec<ProfileItem>,
    #[serde(default)]
    pub buckets: std::collections::BTreeMap<String, Vec<ProfileItem>>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub stats: ProfileStats,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProfileResponse {
    #[serde(default)]
    pub profile: ProfileBody,
    #[serde(default)]
    pub generated_at: Option<String>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ContextEntry {
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ContextResponse {
    #[serde(default)]
    pub org: ContextEntry,
    #[serde(default)]
    pub scopes: Vec<ContextEntry>,
    #[serde(default)]
    pub max_chars: u64,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct DocumentItem {
    #[serde(default)]
    pub doc_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub chunk_count: u64,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct DocumentPage {
    #[serde(default)]
    pub results: Vec<DocumentItem>,
    #[serde(default)]
    pub total: u64,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct RelationItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub src_id: String,
    #[serde(default)]
    pub dst_id: String,
    #[serde(default)]
    pub relation: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RelationPage {
    #[serde(default)]
    pub results: Vec<RelationItem>,
    #[serde(default)]
    pub total: u64,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ReviewItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub memory_id: Option<String>,
    #[serde(default)]
    pub relation_id: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ReviewPage {
    #[serde(default)]
    pub results: Vec<ReviewItem>,
    #[serde(default)]
    pub total: u64,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct AccessKeyItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub revoked_at: Option<String>,
    #[serde(default)]
    pub last_used_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct AccessKeyList {
    #[serde(default)]
    pub results: Vec<AccessKeyItem>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct CreatedAccessKey {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub scopes: Vec<String>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct AuditItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct AuditPage {
    #[serde(default)]
    pub results: Vec<AuditItem>,
    #[serde(default)]
    pub total: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct MemoryHistoryItem {
    #[serde(default)]
    pub event: Option<String>,
    #[serde(default)]
    pub old_memory: Option<String>,
    #[serde(default)]
    pub new_memory: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct MemoryRelationItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub relation: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub memory_id: String,
    #[serde(default)]
    pub memory: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct MemoryRelationsResp {
    #[serde(default)]
    pub relations: Vec<MemoryRelationItem>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ForgetCandidate {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub memory: String,
    #[serde(default)]
    pub score: Option<f64>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub app_id: Option<String>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ForgetPreview {
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub candidates: Vec<ForgetCandidate>,
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub expires_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct MemoryValidity {
    #[serde(default)]
    pub valid_from: Option<String>,
    #[serde(default)]
    pub valid_until: Option<String>,
    #[serde(default)]
    pub superseded_by: Option<String>,
    #[serde(default)]
    pub is_current: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct CoreMemoryBlock {
    #[serde(default)]
    pub block: String,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub chars: u64,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct CoreMemoryList {
    #[serde(default)]
    pub blocks: Vec<CoreMemoryBlock>,
    #[serde(default)]
    pub total_chars: u64,
    #[serde(default)]
    pub max_total_chars: u64,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ReflectObservation {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub frequency: u64,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub memory_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ReflectResponse {
    #[serde(default)]
    pub considered: u64,
    #[serde(default)]
    pub clusters_total: u64,
    #[serde(default)]
    pub observations: Vec<ReflectObservation>,
    #[serde(default)]
    pub llm_calls: u64,
}

// ---------------------------------------------------------------------------
// Memory graph (gateway /v1/graph/): nodes are memories, edges are explicit
// relations or implicit links (similar/session/file/project).
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Deserialize)]
pub struct GraphNode {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub superseded: bool,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub degree: u32,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct GraphEdge {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub relation: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub implicit: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct GraphResponse {
    #[serde(default)]
    pub nodes: Vec<GraphNode>,
    #[serde(default)]
    pub edges: Vec<GraphEdge>,
    #[serde(default)]
    pub node_count: u64,
    #[serde(default)]
    pub edge_count: u64,
    #[serde(default)]
    pub implicit_edges: u64,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub hidden_nodes: u64,
}

/// Graph payload plus the deterministic force-directed layout computed off the
/// UI thread (world coordinates are normalized to roughly [-1, 1]).
#[derive(Clone, Debug, Default)]
pub struct GraphData {
    pub resp: GraphResponse,
    pub pos: Vec<(f32, f32)>,
    pub fetched_at: Option<DateTime<Local>>,
    pub error: Option<String>,
}

impl GraphData {
    pub fn is_empty(&self) -> bool {
        self.resp.nodes.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct GraphParams {
    pub limit: u32,
    pub include_implicit: bool,
    pub include_declined: bool,
    pub include_superseded: bool,
}

impl Default for GraphParams {
    fn default() -> Self {
        Self {
            limit: 300,
            include_implicit: true,
            include_declined: false,
            include_superseded: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct IntelSnapshot {
    pub profile: Option<ProfileResponse>,
    pub context: Option<ContextResponse>,
    pub documents: Vec<DocumentItem>,
    pub documents_total: u64,
    pub relations: Vec<RelationItem>,
    pub relations_total: u64,
    pub review: Vec<ReviewItem>,
    pub review_total: u64,
    pub dreaming: Option<DreamingStatus>,
    pub errors: Vec<String>,
    pub fetched_at: Option<DateTime<Local>>,
}

impl IntelSnapshot {
    pub fn is_empty(&self) -> bool {
        self.profile.is_none()
            && self.context.is_none()
            && self.documents.is_empty()
            && self.relations.is_empty()
            && self.review.is_empty()
            && self.dreaming.is_none()
    }
}

impl ReviewItem {
    /// Best-effort human summary for the review card.
    pub fn summary(&self) -> String {
        for key in ["new_text", "old_text", "reason", "query"] {
            if let Some(text) = self.payload.get(key).and_then(|v| v.as_str()) {
                if !text.trim().is_empty() {
                    return text.trim().to_string();
                }
            }
        }
        self.memory_id
            .clone()
            .or_else(|| self.relation_id.clone())
            .unwrap_or_else(|| self.id.clone())
    }
}

pub fn fmt_count(n: u64) -> String {
    let raw = n.to_string();
    let mut out = String::with_capacity(raw.len() + raw.len() / 3);
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && (raw.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn parse_iso(value: Option<&str>) -> Option<DateTime<Local>> {
    let raw = value?.trim();
    if raw.is_empty() {
        return None;
    }
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.with_timezone(&Local))
}

pub fn ts_millis(value: Option<&str>) -> i64 {
    parse_iso(value)
        .map(|dt| dt.timestamp_millis())
        .unwrap_or(0)
}

/// `MMM d, yyyy HH:mm` in local time, the same compact shape as the dashboard.
pub fn fmt_date_time(value: Option<&str>) -> String {
    parse_iso(value)
        .map(|dt| dt.format("%b %d, %Y %H:%M").to_string())
        .unwrap_or_else(|| "-".to_string())
}

pub fn fmt_time_hms(value: Option<&str>) -> String {
    parse_iso(value)
        .map(|dt| dt.format("%H:%M:%S").to_string())
        .unwrap_or_else(|| "-".to_string())
}

pub fn fmt_full(value: Option<&str>) -> String {
    parse_iso(value)
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "-".to_string())
}

pub fn fmt_relative(value: Option<&str>) -> String {
    let Some(dt) = parse_iso(value) else {
        return "-".to_string();
    };
    let secs = (Local::now() - dt).num_seconds();
    if secs < 0 {
        return "just now".to_string();
    }
    if secs < 60 {
        return format!("{secs}s ago");
    }
    let mins = secs / 60;
    if mins < 60 {
        return format!("{mins}m ago");
    }
    let hours = mins / 60;
    if hours < 24 {
        return format!("{hours}h ago");
    }
    format!("{}d ago", hours / 24)
}

pub fn uptime_since(value: Option<&str>) -> String {
    let Some(dt) = parse_iso(value) else {
        return "-".to_string();
    };
    let secs = (Local::now() - dt).num_seconds().max(0);
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

pub fn meta_str<'a>(memory: &'a Memory, key: &str) -> Option<&'a str> {
    memory.metadata.get(key).and_then(Value::as_str)
}

/// Display kind for a memory, matching the gateway and Monitor conventions.
pub fn memory_kind(memory: &Memory) -> &str {
    meta_str(memory, "kind")
        .filter(|s| !s.trim().is_empty())
        .or_else(|| meta_str(memory, "type"))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("record")
}

/// Optional capture mode (`self_learning`, `incremental_step`, `session_digest`, `exchange`).
pub fn memory_capture_mode(memory: &Memory) -> Option<&str> {
    meta_str(memory, "capture_mode")
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub fn metadata_pretty(memory: &Memory) -> String {
    serde_json::to_string_pretty(&memory.metadata).unwrap_or_else(|_| "{}".to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemSort {
    Newest,
    Oldest,
    Longest,
    Shortest,
    Az,
}

impl MemSort {
    pub const ALL: [MemSort; 5] = [
        MemSort::Newest,
        MemSort::Oldest,
        MemSort::Longest,
        MemSort::Shortest,
        MemSort::Az,
    ];
    pub fn label(self) -> &'static str {
        match self {
            MemSort::Newest => "Newest first",
            MemSort::Oldest => "Oldest first",
            MemSort::Longest => "Longest text",
            MemSort::Shortest => "Shortest text",
            MemSort::Az => "Text A-Z",
        }
    }
}

pub fn filter_memories<'a>(
    memories: &'a [Memory],
    search: &str,
    user: &str,
    agent: &str,
    app: &str,
    kind: &str,
    mode: &str,
) -> Vec<&'a Memory> {
    let needle = search.trim().to_lowercase();
    memories
        .iter()
        .filter(|m| {
            if !user.is_empty() && m.user_id.as_deref() != Some(user) {
                return false;
            }
            if !agent.is_empty() && m.agent_id.as_deref() != Some(agent) {
                return false;
            }
            if !app.is_empty() && m.app_id.as_deref() != Some(app) {
                return false;
            }
            if !kind.is_empty() && memory_kind(m) != kind {
                return false;
            }
            if !mode.is_empty() && memory_capture_mode(m) != Some(mode) {
                return false;
            }
            if needle.is_empty() {
                return true;
            }
            let haystack = format!(
                "{} {} {} {} {} {} {}",
                m.memory,
                m.id,
                m.user_id.as_deref().unwrap_or(""),
                m.agent_id.as_deref().unwrap_or(""),
                m.app_id.as_deref().unwrap_or(""),
                m.run_id.as_deref().unwrap_or(""),
                m.metadata
            )
            .to_lowercase();
            haystack.contains(&needle)
        })
        .collect()
}

pub fn sort_memories(items: &mut [&Memory], sort: MemSort) {
    match sort {
        MemSort::Newest => items.sort_by_key(|a| std::cmp::Reverse(ts_millis(a.created_at.as_deref()))),
        MemSort::Oldest => items.sort_by_key(|a| ts_millis(a.created_at.as_deref())),
        MemSort::Longest => items.sort_by_key(|a| std::cmp::Reverse(a.memory.len())),
        MemSort::Shortest => items.sort_by_key(|a| a.memory.len()),
        MemSort::Az => items.sort_by_key(|a| a.memory.to_lowercase()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReqSort {
    Newest,
    Oldest,
    Slowest,
    Fastest,
}

impl ReqSort {
    pub const ALL: [ReqSort; 4] = [
        ReqSort::Newest,
        ReqSort::Oldest,
        ReqSort::Slowest,
        ReqSort::Fastest,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ReqSort::Newest => "Newest first",
            ReqSort::Oldest => "Oldest first",
            ReqSort::Slowest => "Slowest first",
            ReqSort::Fastest => "Fastest first",
        }
    }
}

pub fn filter_requests<'a>(
    requests: &'a [RequestLog],
    search: &str,
    method: &str,
    status_class: &str,
) -> Vec<&'a RequestLog> {
    let needle = search.trim().to_lowercase();
    requests
        .iter()
        .filter(|r| {
            if !method.is_empty() && !r.method.eq_ignore_ascii_case(method) {
                return false;
            }
            if !status_class.is_empty() {
                let cls = match r.status_code {
                    100..=199 => "1xx",
                    200..=299 => "2xx",
                    300..=399 => "3xx",
                    400..=499 => "4xx",
                    _ => "5xx",
                };
                if cls != status_class {
                    return false;
                }
            }
            if needle.is_empty() {
                return true;
            }
            format!("{} {} {} {}", r.method, r.path, r.status_code, r.auth_type)
                .to_lowercase()
                .contains(&needle)
        })
        .collect()
}

pub fn sort_requests(items: &mut [&RequestLog], sort: ReqSort) {
    match sort {
        ReqSort::Newest => items.sort_by(|a, b| {
            ts_millis(b.created_at.as_deref()).cmp(&ts_millis(a.created_at.as_deref()))
        }),
        ReqSort::Oldest => items.sort_by(|a, b| {
            ts_millis(a.created_at.as_deref()).cmp(&ts_millis(b.created_at.as_deref()))
        }),
        ReqSort::Slowest => items.sort_by(|a, b| b.latency_ms.total_cmp(&a.latency_ms)),
        ReqSort::Fastest => items.sort_by(|a, b| a.latency_ms.total_cmp(&b.latency_ms)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntSort {
    Name,
    MostMemories,
    RecentlyUpdated,
}

impl EntSort {
    pub const ALL: [EntSort; 3] = [
        EntSort::Name,
        EntSort::MostMemories,
        EntSort::RecentlyUpdated,
    ];
    pub fn label(self) -> &'static str {
        match self {
            EntSort::Name => "Name A-Z",
            EntSort::MostMemories => "Most memories",
            EntSort::RecentlyUpdated => "Recently updated",
        }
    }
}

pub fn filter_entities<'a>(entities: &'a [Entity], search: &str, kind: &str) -> Vec<&'a Entity> {
    let needle = search.trim().to_lowercase();
    entities
        .iter()
        .filter(|e| {
            if !kind.is_empty() && e.kind.as_deref().unwrap_or("") != kind {
                return false;
            }
            if needle.is_empty() {
                return true;
            }
            let name = e.name.as_deref().unwrap_or(&e.id);
            format!("{} {} {}", e.id, name, e.kind.as_deref().unwrap_or(""))
                .to_lowercase()
                .contains(&needle)
        })
        .collect()
}

pub fn sort_entities(items: &mut [&Entity], sort: EntSort) {
    match sort {
        EntSort::Name => items.sort_by(|a, b| {
            a.name
                .as_deref()
                .unwrap_or(&a.id)
                .to_lowercase()
                .cmp(&b.name.as_deref().unwrap_or(&b.id).to_lowercase())
        }),
        EntSort::MostMemories => items.sort_by(|a, b| {
            b.total_memories
                .unwrap_or(0)
                .cmp(&a.total_memories.unwrap_or(0))
        }),
        EntSort::RecentlyUpdated => items.sort_by(|a, b| {
            ts_millis(b.updated_at.as_deref()).cmp(&ts_millis(a.updated_at.as_deref()))
        }),
    }
}

pub fn facet_options(facets: &[Facet], memories: &[Memory], field: &str) -> Vec<String> {
    let mut values: Vec<String> = facets.iter().map(|f| f.id.clone()).collect();
    for m in memories {
        let value = match field {
            "user" => m.user_id.as_deref(),
            "agent" => m.agent_id.as_deref(),
            "app" => m.app_id.as_deref(),
            "kind" => Some(memory_kind(m)),
            "mode" => memory_capture_mode(m),
            _ => None,
        };
        if let Some(v) = value {
            if !v.is_empty() {
                values.push(v.to_string());
            }
        }
    }
    values.sort_by_key(|a| a.to_lowercase());
    values.dedup();
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mem(id: &str, text: &str, created: &str, user: &str) -> Memory {
        Memory {
            id: id.to_string(),
            memory: text.to_string(),
            user_id: Some(user.to_string()),
            agent_id: Some("opencode".to_string()),
            app_id: Some("demo".to_string()),
            created_at: Some(created.to_string()),
            metadata: json!({"type": "auto_capture"}),
            ..Default::default()
        }
    }

    #[test]
    fn formats_dates_and_times() {
        let iso = "2026-12-19T12:26:02.391107Z";
        let dt = fmt_date_time(Some(iso));
        assert!(dt.contains("2026") && dt.contains(':'), "got {dt}");
        assert_eq!(fmt_time_hms(Some(iso)).len(), 8);
        assert_eq!(fmt_date_time(None), "-");
    }

    #[test]
    fn filters_and_sorts_memories() {
        let mut self_learned = mem("c", "recovered from tool error", "2026-12-19T12:00:00Z", "u1");
        self_learned.metadata = json!({"kind": "error_resolution", "capture_mode": "self_learning"});
        let items = vec![
            mem("a", "short note", "2026-12-19T10:00:00Z", "u1"),
            mem(
                "b",
                "a much longer memory text",
                "2026-12-19T11:00:00Z",
                "u2",
            ),
            self_learned,
        ];
        let mut found = filter_memories(&items, "longer", "", "", "", "", "");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "b");
        assert_eq!(filter_memories(&items, "", "u1", "", "", "", "").len(), 2);
        assert_eq!(
            filter_memories(&items, "", "u1", "opencode", "demo", "", "").len(),
            2
        );
        assert_eq!(
            filter_memories(&items, "", "", "", "", "auto_capture", "").len(),
            2
        );
        assert_eq!(filter_memories(&items, "", "", "", "", "decision", "").len(), 0);
        assert_eq!(
            filter_memories(&items, "", "", "", "", "", "self_learning")
                .iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>(),
            vec!["c"]
        );
        assert_eq!(
            filter_memories(&items, "", "", "", "", "error_resolution", "self_learning").len(),
            1
        );
        assert_eq!(
            filter_memories(&items, "", "", "", "", "auto_capture", "self_learning").len(),
            0
        );
        assert_eq!(
            facet_options(&[], &items, "mode"),
            vec!["self_learning".to_string()]
        );
        found = filter_memories(&items, "", "", "", "", "", "");
        sort_memories(&mut found, MemSort::Longest);
        assert_eq!(found[0].id, "b");
        sort_memories(&mut found, MemSort::Newest);
        assert_eq!(found[0].id, "c");
        sort_memories(&mut found, MemSort::Shortest);
        assert_eq!(found[0].id, "a");
    }

    #[test]
    fn filters_and_sorts_requests() {
        let items = vec![
            RequestLog {
                id: "1".into(),
                method: "GET".into(),
                path: "/memories".into(),
                status_code: 200,
                latency_ms: 12.0,
                auth_type: "api_key".into(),
                created_at: Some("2026-12-19T10:00:00Z".into()),
            },
            RequestLog {
                id: "2".into(),
                method: "POST".into(),
                path: "/memories".into(),
                status_code: 500,
                latency_ms: 900.0,
                auth_type: "api_key".into(),
                created_at: Some("2026-12-19T11:00:00Z".into()),
            },
        ];
        assert_eq!(filter_requests(&items, "", "POST", "").len(), 1);
        assert_eq!(filter_requests(&items, "", "", "5xx").len(), 1);
        let mut found = filter_requests(&items, "", "", "");
        sort_requests(&mut found, ReqSort::Slowest);
        assert_eq!(found[0].id, "2");
        sort_requests(&mut found, ReqSort::Oldest);
        assert_eq!(found[0].id, "1");
    }

    #[test]
    fn filters_and_sorts_entities() {
        let items = vec![
            Entity {
                id: "opencode".into(),
                kind: Some("agent".into()),
                total_memories: Some(7),
                updated_at: Some("2026-12-19T09:00:00Z".into()),
                ..Default::default()
            },
            Entity {
                id: "rafly".into(),
                kind: Some("user".into()),
                total_memories: Some(78),
                updated_at: Some("2026-12-19T10:00:00Z".into()),
                ..Default::default()
            },
        ];
        let mut found = filter_entities(&items, "open", "");
        assert_eq!(found.len(), 1);
        found = filter_entities(&items, "", "user");
        assert_eq!(found.len(), 1);
        found = filter_entities(&items, "", "");
        sort_entities(&mut found, EntSort::MostMemories);
        assert_eq!(found[0].id, "rafly");
        sort_entities(&mut found, EntSort::RecentlyUpdated);
        assert_eq!(found[0].id, "rafly");
    }

    #[test]
    fn resolves_memory_kind_with_fallback() {
        let mut m = mem("a", "note", "2026-12-19T10:00:00Z", "u1");
        assert_eq!(memory_kind(&m), "auto_capture");
        m.metadata = json!({"kind": "project_learning", "type": "auto_capture"});
        assert_eq!(memory_kind(&m), "project_learning");
        m.metadata = json!({"kind": "", "type": "verification", "capture_mode": "  "});
        assert_eq!(memory_kind(&m), "verification");
        assert_eq!(memory_capture_mode(&m), None);
        m.metadata = json!({"capture_mode": "self_learning"});
        assert_eq!(memory_kind(&m), "record");
        assert_eq!(memory_capture_mode(&m), Some("self_learning"));
        let options = facet_options(&[], &[m], "kind");
        assert_eq!(options, vec!["record".to_string()]);
    }
}
