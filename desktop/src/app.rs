use crate::api;
use crate::config::Config;
use crate::model::*;
use crate::theme::*;
use crate::update;
use crate::views;
use crate::{ambient, theme};
use chrono::Local;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Panel, Pos2, Rect, Sense,
    Stroke, Ui, Vec2,
};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const RAIL_W: f32 = 76.0;
const HEADER_H: f32 = 62.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Memories,
    Requests,
    Entities,
    Intel,
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 6] = [
        Tab::Overview,
        Tab::Memories,
        Tab::Requests,
        Tab::Entities,
        Tab::Intel,
        Tab::Settings,
    ];
    pub fn index(self) -> usize {
        match self {
            Tab::Overview => 0,
            Tab::Memories => 1,
            Tab::Requests => 2,
            Tab::Entities => 3,
            Tab::Intel => 4,
            Tab::Settings => 5,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Memories => "Memories",
            Tab::Requests => "Requests",
            Tab::Entities => "Graph",
            Tab::Intel => "Intel",
            Tab::Settings => "Settings",
        }
    }
    pub fn kicker(self, snap: &Snapshot) -> String {
        match self {
            Tab::Overview => "SYSTEM PULSE  /  LIVE SNAPSHOT".to_string(),
            Tab::Memories => format!(
                "{} RECORDS  /  {} LOADED",
                fmt_count(snap.memories_total),
                snap.memories.len()
            ),
            Tab::Requests => format!("{} CALLS LOGGED  /  READ-ONLY", snap.requests.len()),
            Tab::Entities => format!("MEMORY GRAPH  /  {} ENTITIES", snap.entities.len()),
            Tab::Intel => "PROFILE  /  CONTEXT  /  DOCS  /  REVIEW QUEUE".to_string(),
            Tab::Settings => "GATEWAY, VPS TELEMETRY & REFRESH".to_string(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GraphMode {
    Graph,
    Entities,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastAction {
    OpenSettings,
    Retry,
}

pub struct Toast {
    pub kind: ToastKind,
    pub title: String,
    pub body: String,
    pub action: Option<ToastAction>,
    pub born: Instant,
    pub ttl: Duration,
}

impl ToastKind {
    pub fn accent(self) -> Color32 {
        match self {
            ToastKind::Success => col_mint(),
            ToastKind::Info => col_cyan(),
            ToastKind::Warning => col_gold(),
            ToastKind::Error => col_red(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub enum UpdateDownload {
    #[default]
    Idle,
    Downloading {
        is_msi: bool,
        downloaded: u64,
        total: Option<u64>,
    },
    Ready {
        path: std::path::PathBuf,
        is_msi: bool,
        launched: bool,
    },
    Failed(String),
}

type MemDetailMsg = (
    String,
    Vec<MemoryHistoryItem>,
    Vec<MemoryRelationItem>,
    Option<MemoryValidity>,
);

/// State for v0.1.5 operator panels: scoped API keys, audit log, memory CRUD,
/// drawer history/relations, semantic search, and two-step semantic forget.
#[derive(Default)]
pub struct OpsState {
    // Access keys
    pub keys: Vec<AccessKeyItem>,
    pub keys_loading: bool,
    pub keys_error: Option<String>,
    pub keys_rx: Option<mpsc::Receiver<Result<Vec<AccessKeyItem>, String>>>,
    pub created_key: Option<CreatedAccessKey>,
    pub key_name: String,
    pub key_user: String,
    pub key_app: String,
    pub key_days: String,
    pub key_read: bool,
    pub key_write: bool,
    pub key_delete: bool,
    pub key_admin: bool,
    pub key_action_rx: Option<mpsc::Receiver<Result<Option<CreatedAccessKey>, String>>>,

    // Audit log
    pub audit: Vec<AuditItem>,
    pub audit_total: u64,
    pub audit_loading: bool,
    pub audit_error: Option<String>,
    pub audit_rx: Option<mpsc::Receiver<Result<AuditPage, String>>>,

    // Memory CRUD & semantic search
    pub mem_add_open: bool,
    pub mem_add_text: String,
    pub mem_add_app: String,
    pub mem_add_kind: String,
    pub mem_edit_id: Option<String>,
    pub mem_edit_text: String,
    pub mem_delete_confirm: Option<String>,
    pub mem_op_busy: bool,
    pub mem_op_rx: Option<mpsc::Receiver<Result<String, String>>>,
    pub mem_sem_open: bool,
    pub mem_sem_query: String,
    pub mem_sem_busy: bool,
    pub mem_sem_results: Option<Vec<Memory>>,
    pub mem_sem_rx: Option<mpsc::Receiver<Result<Vec<Memory>, String>>>,

    // Memory drawer live history + relations + bi-temporal validity
    pub mem_detail_for: Option<String>,
    pub mem_history: Vec<MemoryHistoryItem>,
    pub mem_relations: Vec<MemoryRelationItem>,
    pub mem_validity: Option<MemoryValidity>,
    pub mem_detail_rx: Option<mpsc::Receiver<MemDetailMsg>>,

    // Core Memory blocks (Letta-style)
    pub core_blocks: Vec<CoreMemoryBlock>,
    pub core_total_chars: u64,
    pub core_max_chars: u64,
    pub core_loading: bool,
    pub core_error: Option<String>,
    pub core_app: String,
    pub core_block_name: String,
    pub core_block_text: String,
    pub core_rx: Option<mpsc::Receiver<Result<CoreMemoryList, String>>>,
    pub core_action_rx: Option<mpsc::Receiver<Result<String, String>>>,

    // Deterministic Reflect (Hindsight-style, 0 LLM calls)
    pub reflect: Option<ReflectResponse>,
    pub reflect_loading: bool,
    pub reflect_error: Option<String>,
    pub reflect_app: String,
    pub reflect_rx: Option<mpsc::Receiver<Result<ReflectResponse, String>>>,

    // Two-step semantic forget
    pub forget_open: bool,
    pub forget_query: String,
    pub forget_app: String,
    pub forget_preview: Option<ForgetPreview>,
    pub forget_selected: std::collections::HashSet<String>,
    pub forget_confirm: bool,
    pub forget_busy: bool,
    pub forget_preview_rx: Option<mpsc::Receiver<Result<ForgetPreview, String>>>,
    pub forget_exec_rx: Option<mpsc::Receiver<Result<u64, String>>>,
}

pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate { latest: String },
    Available(Box<update::ReleaseInfo>),
    Failed(String),
}

pub struct ThemeAnim {
    pub from: Palette,
    pub to: Palette,
    pub start: Instant,
}

pub struct App {
    pub ctx: egui::Context,
    pub cfg: Config,
    pub draft: Config,
    pub draft_refresh: String,
    pub snap: Snapshot,
    pub loading: bool,
    pub rx: Option<mpsc::Receiver<Snapshot>>,
    pub fetch_gen: u64,
    pub tab: Tab,
    pub last_fetch: Option<Instant>,
    pub toast: Option<Toast>,
    pub last_error_key: Option<String>,

    // Intel view state (profile, context, documents, relations, review, dreaming)
    pub intel: IntelSnapshot,
    pub intel_loading: bool,
    pub intel_rx: Option<mpsc::Receiver<IntelSnapshot>>,
    pub review_rx: Option<mpsc::Receiver<Result<(), String>>>,
    pub review_pending: Option<String>,
    pub dream_rx: Option<mpsc::Receiver<Result<serde_json::Value, String>>>,
    pub dream_running: bool,
    pub org_context_draft: String,
    pub org_context_dirty: bool,
    pub ctx_rx: Option<mpsc::Receiver<Result<(), String>>>,
    pub ping_rx: Option<mpsc::Receiver<Result<u128, String>>>,
    pub ping_pending: bool,

    // Memories view state
    pub mem_search: String,
    pub mem_user: String,
    pub mem_agent: String,
    pub mem_app: String,
    pub mem_sort: MemSort,
    pub mem_page: usize,

    // Requests view state
    pub req_search: String,
    pub req_method: String,
    pub req_status: String,
    pub req_sort: ReqSort,
    pub req_page: usize,

    // Entities / memory graph view state
    pub ent_search: String,
    pub ent_kind: String,
    pub ent_sort: EntSort,
    pub ent_page: usize,
    pub graph_mode: GraphMode,
    pub graph: GraphData,
    pub graph_loading: bool,
    pub graph_rx: Option<mpsc::Receiver<GraphData>>,
    pub graph_gen: u64,
    pub graph_params: GraphParams,
    pub graph_zoom: f32,
    pub graph_pan: (f32, f32),
    pub graph_selected: Option<String>,
    pub graph_hovered: Option<String>,
    pub graph_drag_node: Option<String>,
    pub graph_search: String,
    pub graph_kind: String,
    pub graph_app: String,
    pub graph_show_labels: bool,
    pub graph_hidden_rels: std::collections::HashSet<String>,
    pub graph_hop_depth: u8,
    pub graph_inspector_hover: Option<String>,

    // Memories kind & capture mode filters
    pub mem_kind: String,
    pub mem_mode: String,

    // Appearance
    pub theme: ThemeId,
    pub theme_anim: Option<ThemeAnim>,
    pub tab_anim_start: Option<Instant>,
    pub accent_input: String,

    // Detail drawer
    pub selected_memory: Option<String>,
    pub selected_request: Option<String>,
    pub selected_entity: Option<(String, String)>,
    pub show_secret: bool,
    pub focus_search: bool,
    pub focus_gateway: bool,

    // Update check & native in-app download
    pub update_status: UpdateStatus,
    pub update_popup: bool,
    pub update_interactive: bool,
    pub update_rx: Option<mpsc::Receiver<Result<update::UpdateCheck, String>>>,
    pub update_last_checked: Option<Instant>,
    pub update_dl: UpdateDownload,
    pub update_dl_rx: Option<mpsc::Receiver<update::DownloadEvent>>,

    // Operator panels (keys, audit, memory CRUD, semantic forget)
    pub ops: OpsState,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install(&cc.egui_ctx);
        let cfg = Config::load();
        let active_theme = cfg.theme_id();
        theme::apply_theme(&cc.egui_ctx, active_theme, &cfg.accent_hex);
        let draft_refresh = cfg.refresh_secs.to_string();
        let first_run = cfg.gateway_url.trim().is_empty();
        let accent_input = cfg.accent_hex.clone();
        let ctx = cc.egui_ctx.clone();
        let mut app = Self {
            ctx: ctx.clone(),
            draft: cfg.clone(),
            draft_refresh,
            cfg,
            snap: Snapshot::default(),
            loading: false,
            rx: None,
            fetch_gen: 0,
            tab: if first_run {
                Tab::Settings
            } else {
                Tab::Overview
            },
            last_fetch: None,
            toast: None,
            last_error_key: None,
            intel: IntelSnapshot::default(),
            intel_loading: false,
            intel_rx: None,
            review_rx: None,
            review_pending: None,
            dream_rx: None,
            dream_running: false,
            org_context_draft: String::new(),
            org_context_dirty: false,
            ctx_rx: None,
            ping_rx: None,
            ping_pending: false,
            mem_search: String::new(),
            mem_user: String::new(),
            mem_agent: String::new(),
            mem_app: String::new(),
            mem_sort: MemSort::Newest,
            mem_page: 0,
            mem_kind: String::new(),
            mem_mode: String::new(),
            theme: active_theme,
            theme_anim: None,
            tab_anim_start: Some(Instant::now()),
            accent_input,
            req_search: String::new(),
            req_method: String::new(),
            req_status: String::new(),
            req_sort: ReqSort::Newest,
            req_page: 0,
            ent_search: String::new(),
            ent_kind: String::new(),
            ent_sort: EntSort::MostMemories,
            ent_page: 0,
            graph_mode: GraphMode::Graph,
            graph: GraphData::default(),
            graph_loading: false,
            graph_rx: None,
            graph_gen: 0,
            graph_params: GraphParams::default(),
            graph_zoom: 1.0,
            graph_pan: (0.0, 0.0),
            graph_selected: None,
            graph_hovered: None,
            graph_drag_node: None,
            graph_search: String::new(),
            graph_kind: String::new(),
            graph_app: String::new(),
            graph_show_labels: false,
            graph_hidden_rels: std::collections::HashSet::new(),
            graph_hop_depth: 2,
            graph_inspector_hover: None,
            selected_memory: None,
            selected_request: None,
            selected_entity: None,
            show_secret: false,
            focus_search: false,
            focus_gateway: first_run,
            update_status: UpdateStatus::Idle,
            update_popup: false,
            update_interactive: false,
            update_rx: None,
            update_last_checked: None,
            update_dl: UpdateDownload::Idle,
            update_dl_rx: None,
            ops: OpsState {
                key_read: true,
                mem_add_kind: "project_learning".to_string(),
                core_block_name: "rules".to_string(),
                core_max_chars: 1200,
                ..Default::default()
            },
        };
        app.refresh();
        app.check_updates(false);
        app
    }

    pub fn refresh(&mut self) {
        if self.loading {
            return;
        }
        self.force_refresh();
    }

    /// Starts a fresh snapshot fetch immediately, invalidating any stale in-flight worker.
    pub fn force_refresh(&mut self) {
        self.fetch_gen = self.fetch_gen.wrapping_add(1);
        let gen = self.fetch_gen;
        self.loading = true;
        let cfg = self.cfg.clone();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let snap = api::fetch_snapshot(&cfg);
            let _ = tx.send(snap);
            ctx.request_repaint();
        });
        let _ = gen;
    }

    /// Checks GitHub Releases off the UI thread. Startup checks are silent on
    /// failure; manual checks from Settings report errors and up-to-date state.
    pub fn check_updates(&mut self, interactive: bool) {
        if self.update_rx.is_some() {
            return;
        }
        self.update_interactive = interactive;
        self.update_status = UpdateStatus::Checking;
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            let result = update::check_for_update();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    pub fn is_visible(&self) -> bool {
        self.ctx.input(|i| i.viewport().visible().unwrap_or(true))
    }

    pub fn update_available(&self) -> Option<&update::ReleaseInfo> {
        match &self.update_status {
            UpdateStatus::Available(info) => Some(info.as_ref()),
            _ => None,
        }
    }

    /// Switches the live palette with a short eased colour transition.
    pub fn set_theme(&mut self, id: ThemeId) {
        if self.theme == id {
            return;
        }
        let accent = self.cfg.accent_hex.clone();
        let target = id.palette(&accent);
        let from = pal();
        self.theme = id;
        self.theme_anim = Some(ThemeAnim {
            from,
            to: target,
            start: Instant::now(),
        });
        self.cfg.theme = id.key().to_string();
        self.draft.theme = self.cfg.theme.clone();
        let _ = self.cfg.save();
        theme::sync_window_chrome(id, &accent);
        self.ctx.request_repaint();
    }

    pub fn set_accent(&mut self, hex: &str) {
        let Some(color) = theme::parse_hex(hex) else {
            return;
        };
        let normalized = theme::hex_of(color);
        if self.cfg.accent_hex.eq_ignore_ascii_case(&normalized) {
            return;
        }
        self.cfg.accent_hex = normalized.clone();
        self.draft.accent_hex = normalized.clone();
        let _ = self.cfg.save();
        if self.theme == ThemeId::Acrylic {
            let from = pal();
            let to = ThemeId::Acrylic.palette(&normalized);
            self.theme_anim = Some(ThemeAnim {
                from,
                to,
                start: Instant::now(),
            });
            theme::sync_window_chrome(self.theme, &normalized);
            self.ctx.request_repaint();
        }
    }

    pub fn set_ambient_motion(&mut self, on: bool) {
        if self.cfg.ambient_motion != on {
            self.cfg.ambient_motion = on;
            self.draft.ambient_motion = on;
            let _ = self.cfg.save();
            self.ctx.request_repaint();
        }
    }

    pub fn open_update_popup(&mut self) {
        if self.update_available().is_some() {
            self.update_popup = true;
            self.ctx.request_repaint();
        }
    }

    pub fn dismiss_update(&mut self) {
        self.update_popup = false;
        if let UpdateStatus::Available(info) = &self.update_status {
            if !info.version.is_empty() && self.cfg.dismissed_update != info.version {
                self.cfg.dismissed_update = info.version.clone();
                self.draft.dismissed_update = info.version.clone();
                let _ = self.cfg.save();
            }
        }
    }

    pub fn start_update_download(&mut self, is_msi: bool) {
        if self.update_dl_rx.is_some() {
            return;
        }
        let Some(info) = self.update_available().cloned() else {
            return;
        };
        let (url, name, sha) = if is_msi {
            (info.msi_url, info.msi_name.unwrap_or_else(|| "Mem0Setup.msi".into()), info.msi_sha256)
        } else {
            (
                info.zip_url,
                info.zip_name.unwrap_or_else(|| format!("Mem0Monitor-portable-{}-win64.zip", info.version)),
                info.zip_sha256,
            )
        };
        let Some(url) = url else {
            self.update_dl = UpdateDownload::Failed("Release asset URL is missing.".to_string());
            return;
        };
        self.update_dl = UpdateDownload::Downloading {
            is_msi,
            downloaded: 0,
            total: if is_msi { info.msi_size } else { info.zip_size },
        };
        let (tx, rx) = mpsc::channel();
        self.update_dl_rx = Some(rx);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            update::download_asset(&url, &name, sha.as_deref(), is_msi, tx, ctx);
        });
    }

    fn poll_update_download(&mut self) {
        let mut events = Vec::new();
        if let Some(rx) = self.update_dl_rx.as_ref() {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        let mut done = false;
        for ev in events {
            match ev {
                update::DownloadEvent::Progress { downloaded, total } => {
                    let is_msi = matches!(self.update_dl, UpdateDownload::Downloading { is_msi: true, .. });
                    self.update_dl = UpdateDownload::Downloading {
                        is_msi,
                        downloaded,
                        total,
                    };
                }
                update::DownloadEvent::Done { path, is_msi } => {
                    done = true;
                    let mut launched = false;
                    if is_msi {
                        match update::launch_msi(&path) {
                            Ok(()) => {
                                launched = true;
                                self.toast_success("Installer launched", "Close Mem0 Monitor to complete upgrade.");
                            }
                            Err(err) => {
                                self.toast_error("Installer launch failed", err);
                            }
                        }
                    } else {
                        self.toast_success("Download verified", format!("Saved to {}", path.display()));
                    }
                    self.update_dl = UpdateDownload::Ready { path, is_msi, launched };
                }
                update::DownloadEvent::Failed(err) => {
                    done = true;
                    self.update_dl = UpdateDownload::Failed(err);
                }
            }
        }
        if done {
            self.update_dl_rx = None;
        }
    }

    pub fn load_keys(&mut self) {
        if self.ops.keys_rx.is_some() { return; }
        self.ops.keys_loading = true;
        self.ops.keys_error = None;
        let cfg = self.cfg.clone();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.ops.keys_rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(api::fetch_keys(&cfg)); ctx.request_repaint(); });
    }

    pub fn create_access_key(&mut self) {
        if self.ops.key_action_rx.is_some() { return; }
        let mut scopes = Vec::new();
        if self.ops.key_read { scopes.push("read".to_string()); }
        if self.ops.key_write { scopes.push("write".to_string()); }
        if self.ops.key_delete { scopes.push("delete".to_string()); }
        if self.ops.key_admin { scopes.push("admin".to_string()); }
        let name = self.ops.key_name.trim().to_string();
        if name.is_empty() || scopes.is_empty() {
            self.toast_warning("Key details required", "Enter a name and select at least one scope.", None);
            return;
        }
        let days = self.ops.key_days.trim().parse::<u64>().ok().filter(|&d| (1..=3650).contains(&d));
        let cfg = self.cfg.clone();
        let user = self.ops.key_user.clone();
        let app_id = self.ops.key_app.clone();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.ops.key_action_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(api::create_key(&cfg, &name, &scopes, &user, &app_id, days).map(Some));
            ctx.request_repaint();
        });
    }

    pub fn revoke_access_key(&mut self, key_id: String) {
        if self.ops.key_action_rx.is_some() { return; }
        let cfg = self.cfg.clone();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.ops.key_action_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(api::revoke_key(&cfg, &key_id).map(|()| None));
            ctx.request_repaint();
        });
    }

    pub fn load_audit(&mut self) {
        if self.ops.audit_rx.is_some() { return; }
        self.ops.audit_loading = true;
        self.ops.audit_error = None;
        let cfg = self.cfg.clone();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.ops.audit_rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(api::fetch_audit(&cfg, 80)); ctx.request_repaint(); });
    }

    pub fn add_memory_now(&mut self) {
        if self.ops.mem_op_rx.is_some() || self.ops.mem_add_text.trim().is_empty() { return; }
        self.ops.mem_op_busy = true;
        let (cfg, text, app_id, kind, ctx) = (self.cfg.clone(), self.ops.mem_add_text.clone(), self.ops.mem_add_app.clone(), self.ops.mem_add_kind.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.mem_op_rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(api::add_memory(&cfg, &text, "rafly", &app_id, &kind).map(|s| format!("Memory saved ({s})."))); ctx.request_repaint(); });
    }

    pub fn save_memory_edit(&mut self, id: String, text: String) {
        if self.ops.mem_op_rx.is_some() || text.trim().is_empty() { return; }
        self.ops.mem_op_busy = true;
        let (cfg, ctx) = (self.cfg.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.mem_op_rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(api::update_memory(&cfg, &id, &text).map(|()| "Memory updated.".into())); ctx.request_repaint(); });
    }

    pub fn delete_memory_now(&mut self, id: String) {
        if self.ops.mem_op_rx.is_some() { return; }
        self.ops.mem_op_busy = true;
        let (cfg, ctx) = (self.cfg.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.mem_op_rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(api::delete_memory(&cfg, &id).map(|()| "Memory deleted.".into())); ctx.request_repaint(); });
    }

    pub fn search_memories_semantic(&mut self) {
        if self.ops.mem_sem_rx.is_some() || self.ops.mem_sem_query.trim().is_empty() { return; }
        self.ops.mem_sem_busy = true;
        let (cfg, q, app_id, ctx) = (self.cfg.clone(), self.ops.mem_sem_query.clone(), self.mem_app.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.mem_sem_rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(api::search_memories_live(&cfg, &q, &app_id)); ctx.request_repaint(); });
    }

    pub fn ensure_memory_detail(&mut self, id: &str) {
        if self.ops.mem_detail_for.as_deref() == Some(id) { return; }
        self.ops.mem_detail_for = Some(id.to_string());
        self.ops.mem_history.clear();
        self.ops.mem_relations.clear();
        self.ops.mem_validity = None;
        let (cfg, mid, ctx) = (self.cfg.clone(), id.to_string(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.mem_detail_rx = Some(rx);
        std::thread::spawn(move || {
            let h = api::fetch_memory_history(&cfg, &mid).unwrap_or_default();
            let r = api::fetch_memory_relations(&cfg, &mid).unwrap_or_default();
            let v = api::fetch_memory_validity(&cfg, &mid).ok();
            let _ = tx.send((mid, h, r, v));
            ctx.request_repaint();
        });
    }

    pub fn load_core_blocks(&mut self) {
        if self.ops.core_rx.is_some() { return; }
        self.ops.core_loading = true;
        self.ops.core_error = None;
        let (cfg, app_id, ctx) = (self.cfg.clone(), self.ops.core_app.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.core_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(api::fetch_core_blocks(&cfg, &app_id));
            ctx.request_repaint();
        });
    }

    pub fn save_core_block(&mut self) {
        if self.ops.core_action_rx.is_some() { return; }
        let name = self.ops.core_block_name.trim().to_string();
        let text = self.ops.core_block_text.trim().to_string();
        if name.is_empty() || text.is_empty() {
            self.toast_warning("Core block required", "Enter both block name and text.", None);
            return;
        }
        let (cfg, app_id, ctx) = (self.cfg.clone(), self.ops.core_app.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.core_action_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(api::put_core_block(&cfg, &name, &app_id, &text).map(|()| format!("Core block '{name}' saved.")));
            ctx.request_repaint();
        });
    }

    pub fn remove_core_block(&mut self, name: String) {
        if self.ops.core_action_rx.is_some() { return; }
        let (cfg, app_id, ctx) = (self.cfg.clone(), self.ops.core_app.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.core_action_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(api::delete_core_block(&cfg, &name, &app_id).map(|()| format!("Core block '{name}' deleted.")));
            ctx.request_repaint();
        });
    }

    pub fn run_reflect(&mut self) {
        if self.ops.reflect_rx.is_some() { return; }
        self.ops.reflect_loading = true;
        self.ops.reflect_error = None;
        let (cfg, app_id, ctx) = (self.cfg.clone(), self.ops.reflect_app.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.reflect_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(api::fetch_reflect(&cfg, &app_id, 2, 12));
            ctx.request_repaint();
        });
    }

    pub fn run_forget_preview(&mut self) {
        if self.ops.forget_preview_rx.is_some() || self.ops.forget_query.trim().is_empty() { return; }
        self.ops.forget_busy = true;
        self.ops.forget_confirm = false;
        let (cfg, q, app_id, ctx) = (self.cfg.clone(), self.ops.forget_query.clone(), self.ops.forget_app.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.forget_preview_rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(api::forget_preview(&cfg, &q, &app_id)); ctx.request_repaint(); });
    }

    pub fn run_forget_execute(&mut self) {
        if self.ops.forget_exec_rx.is_some() || !self.ops.forget_confirm { return; }
        let Some(p) = self.ops.forget_preview.as_ref() else { return; };
        let ids: Vec<String> = self.ops.forget_selected.iter().cloned().collect();
        if ids.is_empty() { return; }
        self.ops.forget_busy = true;
        let (cfg, token, ctx) = (self.cfg.clone(), p.token.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        self.ops.forget_exec_rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(api::forget_execute(&cfg, &token, &ids)); ctx.request_repaint(); });
    }

    fn tick_theme(&mut self) {
        if let Some(anim) = self.theme_anim.take() {
            let t = anim.start.elapsed().as_secs_f32() / 0.42;
            if t >= 1.0 {
                set_palette(anim.to);
                apply_visuals(&self.ctx);
            } else {
                let e = ease_out_cubic(t);
                set_palette(anim.from.lerp(&anim.to, e));
                apply_visuals(&self.ctx);
                self.theme_anim = Some(anim);
                self.ctx.request_repaint();
            }
        }
        let accent = self.cfg.accent_hex.clone();
        theme::sync_window_chrome(self.theme, &accent);
    }

    fn set_toast(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        body: impl Into<String>,
        action: Option<ToastAction>,
        secs: u64,
    ) {
        self.toast = Some(Toast {
            kind,
            title: title.into(),
            body: body.into(),
            action,
            born: Instant::now(),
            ttl: Duration::from_secs(secs),
        });
    }

    pub fn toast_success(&mut self, title: impl Into<String>, body: impl Into<String>) {
        self.set_toast(ToastKind::Success, title, body, None, 4);
    }

    pub fn toast_info(&mut self, title: impl Into<String>, body: impl Into<String>) {
        self.set_toast(ToastKind::Info, title, body, None, 4);
    }

    pub fn toast_warning(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        action: Option<ToastAction>,
    ) {
        self.set_toast(ToastKind::Warning, title, body, action, 7);
    }

    pub fn toast_error(&mut self, title: impl Into<String>, body: impl Into<String>) {
        self.set_toast(ToastKind::Error, title, body, None, 8);
    }

    pub fn open_settings(&mut self) {
        self.goto(Tab::Settings);
        self.focus_gateway =
            self.cfg.gateway_url.trim().is_empty() || self.cfg.api_key.trim().is_empty();
    }

    pub fn goto(&mut self, tab: Tab) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.tab_anim_start = Some(Instant::now());
        self.selected_memory = None;
        self.selected_request = None;
        self.selected_entity = None;
        match tab {
            Tab::Settings => {
                self.draft = self.cfg.clone();
                self.draft_refresh = self.cfg.refresh_secs.to_string();
                self.load_keys();
                self.load_audit();
            }
            Tab::Memories => self.mem_page = 0,
            Tab::Requests => self.req_page = 0,
            Tab::Entities => {
                self.ent_page = 0;
                self.load_graph();
            }
            Tab::Intel => {
                self.load_intel();
                self.load_core_blocks();
            }
            Tab::Overview => {}
        }
    }

    pub fn save_settings(&mut self) {
        let mut next = self.draft.clone();
        next.gateway_url = next.gateway_url.trim().trim_end_matches('/').to_string();
        next.api_key = next.api_key.trim().to_string();
        next.instabox_api_key = next.instabox_api_key.trim().to_string();
        next.instabox_machine_id = next.instabox_machine_id.trim().to_string();
        next.instabox_api_base = next
            .instabox_api_base
            .trim()
            .trim_end_matches('/')
            .to_string();

        if next.gateway_url.is_empty() {
            self.focus_gateway = true;
            self.toast_warning(
                "Gateway URL required",
                "Enter the full Mem0 gateway URL, for example https://mem0.example.com.",
                None,
            );
            return;
        }
        if !api::valid_url(&next.gateway_url) {
            self.focus_gateway = true;
            self.toast_warning(
                "Invalid gateway URL",
                "Use a valid http:// or https:// URL without spaces or query parameters.",
                None,
            );
            return;
        }
        if next.api_key.is_empty() {
            self.toast_warning(
                "Gateway API key required",
                "Add the gateway API key configured as MEM0_SERVER_API_KEY on the VPS.",
                None,
            );
            return;
        }
        if !next.instabox_api_base.is_empty() && !api::valid_url(&next.instabox_api_base) {
            self.toast_warning(
                "Invalid InstaBox API base",
                "Leave it blank for the default https://api.instabox.sh, or enter a valid http(s):// URL.",
                None,
            );
            return;
        }
        let parsed = match self.draft_refresh.trim().parse::<u64>() {
            Ok(secs) if (5..=3600).contains(&secs) => secs,
            _ => {
                self.toast_warning(
                    "Invalid refresh interval",
                    "Use a whole number between 5 and 3600 seconds.",
                    None,
                );
                return;
            }
        };

        next.refresh_secs = parsed;
        self.draft_refresh = parsed.to_string();
        self.draft = next.clone();
        match next.save() {
            Ok(path) => {
                self.cfg = next;
                self.last_error_key = None;
                let detail = if self.draft.instabox_api_key.is_empty()
                    != self.draft.instabox_machine_id.is_empty()
                {
                    "Saved. Add both InstaBox fields to enable VPS telemetry.".to_string()
                } else if self.cfg.gateway_url.to_ascii_lowercase().starts_with("http://")
                    && !self.cfg.gateway_url.contains("localhost")
                    && !self.cfg.gateway_url.contains("127.0.0.1")
                {
                    format!("Saved (warning: cleartext http://). Reconnecting. {}", path.display())
                } else {
                    format!("Reconnecting with the new settings. {}", path.display())
                };
                self.toast_success("Configuration saved", detail);
                // Drop any in-flight stale fetches so the new gateway config takes effect now.
                self.graph_rx = None;
                self.graph_loading = false;
                self.intel_rx = None;
                self.intel_loading = false;
                self.force_refresh();
            }
            Err(err) => {
                self.toast_error("Could not save configuration", err);
            }
        }
    }

    pub fn connect_status(&self) -> (Conn, &'static str, Color32) {
        let conn = self.snap.conn.unwrap_or(Conn::Unknown);
        match conn {
            Conn::Online => (conn, "ONLINE", col_accent()),
            Conn::AuthError => (conn, "AUTH ERROR", col_gold()),
            Conn::Offline => (conn, "OFFLINE", col_red()),
            Conn::Unknown => (conn, "SYNCING", col_dim()),
        }
    }

    fn handle_fetch_errors(&mut self) {
        let errs = self.snap.errors.clone();
        if errs.is_empty() {
            self.last_error_key = None;
            return;
        }
        let key = errs.join(" | ");
        if self.last_error_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.last_error_key = Some(key);
        let first = errs.first().cloned().unwrap_or_default();
        let lower = first.to_lowercase();
        if lower.contains("gateway url is not configured") || self.cfg.trimmed_gateway().is_empty()
        {
            self.toast_warning(
                "Connect your gateway",
                "Enter your gateway URL and API key in Settings (6) to start syncing.",
                Some(ToastAction::OpenSettings),
            );
        } else if self.snap.conn == Some(Conn::AuthError) {
            self.toast_warning(
                "Authentication failed",
                first,
                Some(ToastAction::OpenSettings),
            );
        } else if self.snap.conn == Some(Conn::Offline) {
            self.set_toast(
                ToastKind::Error,
                "Gateway unreachable",
                first,
                Some(ToastAction::Retry),
                8,
            );
        } else if errs.len() > 1 {
            self.set_toast(
                ToastKind::Warning,
                format!("{} sync issues", errs.len()),
                format!("{first}  (+{} more - see Overview)", errs.len() - 1),
                Some(ToastAction::Retry),
                7,
            );
        } else {
            self.set_toast(
                ToastKind::Warning,
                "Sync issue",
                first,
                Some(ToastAction::Retry),
                7,
            );
        }
    }

    pub fn load_graph(&mut self) {
        if self.graph_loading {
            return;
        }
        self.force_load_graph();
    }

    pub fn force_load_graph(&mut self) {
        self.graph_gen = self.graph_gen.wrapping_add(1);
        self.graph_loading = true;
        let cfg = self.cfg.clone();
        let params = self.graph_params.clone();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.graph_rx = Some(rx);
        std::thread::spawn(move || {
            let data = api::fetch_graph_with(&cfg, &params);
            let _ = tx.send(data);
            ctx.request_repaint();
        });
    }

    fn poll_graph(&mut self) {
        let result = match self.graph_rx.as_ref() {
            Some(rx) => rx.try_recv(),
            None => return,
        };
        match result {
            Ok(data) => {
                let still_exists = self
                    .graph_selected
                    .as_deref()
                    .map(|id| data.resp.nodes.iter().any(|n| n.id == id))
                    .unwrap_or(false);
                if !still_exists {
                    self.graph_selected = None;
                }
                self.graph = data;
                self.graph_loading = false;
                self.graph_rx = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.graph_loading = false;
                self.graph_rx = None;
                self.graph.error =
                    Some("Graph worker stopped unexpectedly. Press R to retry.".to_string());
            }
        }
    }

    pub fn load_intel(&mut self) {
        if self.intel_loading {
            return;
        }
        self.intel_loading = true;
        let cfg = self.cfg.clone();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.intel_rx = Some(rx);
        std::thread::spawn(move || {
            let intel = api::fetch_intel(&cfg);
            let _ = tx.send(intel);
            ctx.request_repaint();
        });
    }

    fn poll_intel(&mut self) {
        let result = match self.intel_rx.as_ref() {
            Some(rx) => rx.try_recv(),
            None => return,
        };
        match result {
            Ok(intel) => {
                if !self.org_context_dirty {
                    self.org_context_draft = intel
                        .context
                        .as_ref()
                        .map(|c| c.org.text.clone())
                        .unwrap_or_default();
                }
                self.intel = intel;
                self.intel_loading = false;
                self.intel_rx = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.intel_loading = false;
                self.intel_rx = None;
                self.intel
                    .errors
                    .push("Intel worker stopped unexpectedly. Press R to retry.".to_string());
            }
        }
    }

    pub fn run_dreaming(&mut self, dry_run: bool) {
        if self.dream_rx.is_some() {
            return;
        }
        self.dream_running = true;
        let cfg = self.cfg.clone();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.dream_rx = Some(rx);
        std::thread::spawn(move || {
            let res = api::run_dreaming(&cfg, dry_run);
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    fn poll_dreaming(&mut self) {
        let result = match self.dream_rx.as_ref() {
            Some(rx) => rx.try_recv(),
            None => return,
        };
        match result {
            Ok(Ok(stats)) => {
                self.dream_rx = None;
                self.dream_running = false;
                let dups = stats.get("duplicates_found").and_then(|v| v.as_u64()).unwrap_or(0);
                let created = stats.get("reviews_created").and_then(|v| v.as_u64()).unwrap_or(0);
                let exp = stats.get("expiry_found").and_then(|v| v.as_u64()).unwrap_or(0);
                let dry = stats.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);
                let title = if dry { "Dreaming preview done" } else { "Dreaming cycle complete" };
                self.toast_success(
                    title,
                    format!("{dups} duplicate(s), {exp} expiry candidate(s), {created} review(s) queued."),
                );
                self.load_intel();
            }
            Ok(Err(err)) => {
                self.dream_rx = None;
                self.dream_running = false;
                self.toast_error("Dreaming cycle failed", err);
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.dream_rx = None;
                self.dream_running = false;
            }
        }
    }

    pub fn save_org_context(&mut self) {
        if self.ctx_rx.is_some() {
            return;
        }
        let cfg = self.cfg.clone();
        let text = self.org_context_draft.clone();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.ctx_rx = Some(rx);
        std::thread::spawn(move || {
            let res = api::put_context_org(&cfg, &text);
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    fn poll_context(&mut self) {
        let result = match self.ctx_rx.as_ref() {
            Some(rx) => rx.try_recv(),
            None => return,
        };
        match result {
            Ok(Ok(())) => {
                self.ctx_rx = None;
                self.org_context_dirty = false;
                self.toast_success("Org context saved", "New memories will use the updated policy.");
                self.load_intel();
            }
            Ok(Err(err)) => {
                self.ctx_rx = None;
                self.toast_error("Context save failed", err);
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => self.ctx_rx = None,
        }
    }

    pub fn ping_now(&mut self) {
        if self.ping_rx.is_some() {
            return;
        }
        self.ping_pending = true;
        let mut cfg = self.draft.clone();
        cfg.gateway_url = cfg.gateway_url.trim().trim_end_matches('/').to_string();
        cfg.api_key = cfg.api_key.trim().to_string();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.ping_rx = Some(rx);
        std::thread::spawn(move || {
            let res = api::ping_gateway(&cfg);
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    fn poll_ping(&mut self) {
        let result = match self.ping_rx.as_ref() {
            Some(rx) => rx.try_recv(),
            None => return,
        };
        match result {
            Ok(Ok(ms)) => {
                self.ping_rx = None;
                self.ping_pending = false;
                self.toast_success("Gateway reachable", format!("Ping succeeded in {ms} ms."));
            }
            Ok(Err(err)) => {
                self.ping_rx = None;
                self.ping_pending = false;
                self.toast_error("Connection test failed", err);
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.ping_rx = None;
                self.ping_pending = false;
            }
        }
    }

    pub fn decide_review(&mut self, review_id: String, action: &'static str) {
        if self.review_rx.is_some() {
            return;
        }
        self.review_pending = Some(review_id.clone());
        let cfg = self.cfg.clone();
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.review_rx = Some(rx);
        std::thread::spawn(move || {
            let result = api::decide_review(&cfg, &review_id, action);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    fn poll_review(&mut self) {
        let result = match self.review_rx.as_ref() {
            Some(rx) => rx.try_recv(),
            None => return,
        };
        match result {
            Ok(Ok(())) => {
                self.review_rx = None;
                self.review_pending = None;
                self.toast_success("Review decided", "The relation queue was updated.");
                self.load_intel();
            }
            Ok(Err(err)) => {
                self.review_rx = None;
                self.review_pending = None;
                self.toast_error("Review failed", err);
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.review_rx = None;
                self.review_pending = None;
            }
        }
    }

    fn poll_worker(&mut self) {
        let result = match self.rx.as_ref() {
            Some(rx) => rx.try_recv(),
            None => return,
        };
        match result {
            Ok(snap) => {
                self.snap = snap;
                self.loading = false;
                self.rx = None;
                self.last_fetch = Some(Instant::now());
                self.handle_fetch_errors();
                if self.tab == Tab::Intel {
                    self.load_intel();
                }
                if self.tab == Tab::Entities {
                    self.load_graph();
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.loading = false;
                self.rx = None;
                self.last_fetch = Some(Instant::now());
                self.snap.conn = Some(Conn::Offline);
                self.snap.errors =
                    vec!["Refresh worker stopped unexpectedly. Press R to retry.".to_string()];
                self.handle_fetch_errors();
            }
        }
    }

    fn poll_ops(&mut self) {
        if let Some(res) = self.ops.keys_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.keys_rx = None;
            self.ops.keys_loading = false;
            match res {
                Ok(list) => self.ops.keys = list,
                Err(e) => self.ops.keys_error = Some(e),
            }
        }
        if let Some(res) = self.ops.key_action_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.key_action_rx = None;
            match res {
                Ok(Some(created)) => {
                    self.ops.created_key = Some(created);
                    self.ops.key_name.clear();
                    self.toast_success("Access key created", "Copy the token now; it is only shown once.");
                    self.load_keys();
                    self.load_audit();
                }
                Ok(None) => {
                    self.toast_success("Access key revoked", "The key can no longer authenticate.");
                    self.load_keys();
                    self.load_audit();
                }
                Err(e) => self.toast_error("Key action failed", e),
            }
        }
        if let Some(res) = self.ops.audit_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.audit_rx = None;
            self.ops.audit_loading = false;
            match res {
                Ok(page) => {
                    self.ops.audit = page.results;
                    self.ops.audit_total = page.total;
                }
                Err(e) => self.ops.audit_error = Some(e),
            }
        }
        if let Some(res) = self.ops.mem_op_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.mem_op_rx = None;
            self.ops.mem_op_busy = false;
            match res {
                Ok(msg) => {
                    self.toast_success("Memory updated", msg);
                    self.ops.mem_add_text.clear();
                    self.ops.mem_add_open = false;
                    self.ops.mem_edit_id = None;
                    self.ops.mem_delete_confirm = None;
                    self.force_refresh();
                }
                Err(e) => self.toast_error("Memory operation failed", e),
            }
        }
        if let Some(res) = self.ops.mem_sem_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.mem_sem_rx = None;
            self.ops.mem_sem_busy = false;
            match res {
                Ok(list) => self.ops.mem_sem_results = Some(list),
                Err(e) => self.toast_error("Semantic search failed", e),
            }
        }
        if let Some((mid, h, r, v)) = self.ops.mem_detail_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.mem_detail_rx = None;
            if self.selected_memory.as_deref() == Some(mid.as_str()) {
                self.ops.mem_history = h;
                self.ops.mem_relations = r;
                self.ops.mem_validity = v;
            }
        }
        if let Some(res) = self.ops.core_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.core_rx = None;
            self.ops.core_loading = false;
            match res {
                Ok(list) => {
                    self.ops.core_blocks = list.blocks;
                    self.ops.core_total_chars = list.total_chars;
                    self.ops.core_max_chars = list.max_total_chars.max(1200);
                }
                Err(e) => self.ops.core_error = Some(e),
            }
        }
        if let Some(res) = self.ops.core_action_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.core_action_rx = None;
            match res {
                Ok(msg) => {
                    self.toast_success("Core memory updated", msg);
                    self.ops.core_block_text.clear();
                    self.load_core_blocks();
                }
                Err(e) => self.toast_error("Core memory failed", e),
            }
        }
        if let Some(res) = self.ops.reflect_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.reflect_rx = None;
            self.ops.reflect_loading = false;
            match res {
                Ok(data) => self.ops.reflect = Some(data),
                Err(e) => self.ops.reflect_error = Some(e),
            }
        }
        if let Some(res) = self.ops.forget_preview_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.forget_preview_rx = None;
            self.ops.forget_busy = false;
            match res {
                Ok(prev) => {
                    self.ops.forget_selected = prev.candidates.iter().map(|c| c.id.clone()).collect();
                    self.ops.forget_preview = Some(prev);
                }
                Err(e) => self.toast_error("Forget preview failed", e),
            }
        }
        if let Some(res) = self.ops.forget_exec_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ops.forget_exec_rx = None;
            self.ops.forget_busy = false;
            match res {
                Ok(n) => {
                    self.toast_success("Semantic forget complete", format!("Deleted {n} memor(ies)."));
                    self.ops.forget_preview = None;
                    self.ops.forget_selected.clear();
                    self.ops.forget_confirm = false;
                    self.ops.forget_open = false;
                    self.force_refresh();
                }
                Err(e) => self.toast_error("Semantic forget failed", e),
            }
        }
    }

    fn poll_update(&mut self) {
        let result = match self.update_rx.as_ref() {
            Some(rx) => rx.try_recv(),
            None => return,
        };
        match result {
            Ok(Ok(check)) => {
                self.update_rx = None;
                self.update_last_checked = Some(Instant::now());
                let interactive = self.update_interactive;
                if check.available {
                    let version = check.release.version.clone();
                    let already_dismissed =
                        !interactive && self.cfg.dismissed_update.eq_ignore_ascii_case(&version);
                    self.update_status = UpdateStatus::Available(Box::new(check.release));
                    if !already_dismissed {
                        self.update_popup = true;
                    }
                } else {
                    self.update_status = UpdateStatus::UpToDate {
                        latest: check.latest.clone(),
                    };
                    if interactive {
                        self.toast_success(
                            "You're up to date",
                            format!(
                                "Mem0 Monitor v{} is the latest release.",
                                update::current_version()
                            ),
                        );
                    }
                }
            }
            Ok(Err(err)) => {
                self.update_rx = None;
                self.update_status = UpdateStatus::Failed(err.clone());
                if self.update_interactive {
                    self.toast_error("Update check failed", err);
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.update_rx = None;
                let msg = "Update worker stopped unexpectedly.".to_string();
                self.update_status = UpdateStatus::Failed(msg.clone());
                if self.update_interactive {
                    self.toast_error("Update check failed", msg);
                }
            }
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if self.update_popup {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
            self.goto(Tab::Memories);
            self.focus_search = true;
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape))
            && (self.selected_memory.take().is_some()
                || self.selected_request.take().is_some()
                || self.selected_entity.take().is_some()
                || self.graph_selected.take().is_some())
        {
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let modifiers = ctx.input(|i| i.modifiers);
        if modifiers.ctrl || modifiers.command || modifiers.alt {
            return;
        }
        let pressed = |key: egui::Key| ctx.input(|i| i.key_pressed(key));
        if pressed(egui::Key::Num1) {
            self.goto(Tab::Overview);
        } else if pressed(egui::Key::Num2) {
            self.goto(Tab::Memories);
        } else if pressed(egui::Key::Num3) {
            self.goto(Tab::Requests);
        } else if pressed(egui::Key::Num4) {
            self.goto(Tab::Entities);
        } else if pressed(egui::Key::Num5) {
            self.goto(Tab::Intel);
        } else if pressed(egui::Key::Num6) {
            self.goto(Tab::Settings);
        } else if pressed(egui::Key::R) || pressed(egui::Key::F5) {
            self.refresh();
        } else if pressed(egui::Key::Slash) {
            self.goto(Tab::Memories);
            self.focus_search = true;
        }
    }

    fn auto_refresh_tick(&mut self) {
        // Pause polling while the window is minimized/hidden to keep CPU and
        // network quiet; the first visible frame refreshes if the interval elapsed.
        if !self.cfg.auto_refresh || self.loading || !self.is_visible() {
            return;
        }
        let interval = Duration::from_secs(self.cfg.refresh_secs.max(5));
        if let Some(last) = self.last_fetch {
            if last.elapsed() >= interval {
                self.refresh();
            }
        }
    }

    fn left_rail(&mut self, root: &mut Ui) {
        let ctx = root.ctx().clone();
        Panel::left("rail")
            .exact_size(RAIL_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(col_ink()).inner_margin(Margin::same(0)))
            .show(root, |ui| {
                let full = ui.available_rect_before_wrap();
                let p = ui.painter();
                // brand block
                brand_glyph(
                    p,
                    Pos2::new(full.center().x, full.top() + 30.0),
                    col_accent(),
                );
                p.text(
                    Pos2::new(full.center().x, full.top() + 56.0),
                    Align2::CENTER_CENTER,
                    "MEM0",
                    mono_id(9.2),
                    col_text(),
                );
                p.text(
                    Pos2::new(full.center().x, full.top() + 67.0),
                    Align2::CENTER_CENTER,
                    "MONITOR",
                    mono_id(6.8),
                    col_faint(),
                );
                p.vline(
                    full.left() + RAIL_W - 0.5,
                    full.y_range(),
                    Stroke::new(1.0, col_rule_soft()),
                );

                let mut y = full.top() + 92.0;
                for tab in Tab::ALL {
                    let rect = Rect::from_min_size(
                        Pos2::new(full.left() + 10.0, y),
                        Vec2::new(RAIL_W - 20.0, 54.0),
                    );
                    let resp =
                        ui.interact(rect, ui.scope_id().with(("nav", tab.index())), Sense::click());
                    let active = self.tab == tab;
                    let hovered = resp.hovered();
                    let active_t = anim_bool(ui.ctx(), resp.id.with("on"), active, 0.20);
                    let hover_t = anim_bool(ui.ctx(), resp.id.with("hover"), hovered, 0.14);
                    let color = lerp_color(
                        lerp_color(col_dim(), col_text(), hover_t),
                        col_accent(),
                        active_t,
                    );
                    let p = ui.painter_at(rect);
                    let bg_t = (active_t + hover_t * 0.5 * (1.0 - active_t)).clamp(0.0, 1.0);
                    if bg_t > 0.01 {
                        p.rect_filled(
                            rect,
                            CornerRadius::same(7),
                            tint(
                                lerp_color(col_surface(), col_card_hi(), active_t),
                                (255.0 * bg_t) as u8,
                            ),
                        );
                    }
                    if active_t > 0.01 {
                        p.rect_stroke(
                            rect,
                            CornerRadius::same(7),
                            Stroke::new(1.0, tint(col_rule(), (255.0 * active_t) as u8)),
                            egui::StrokeKind::Inside,
                        );
                        let bar_h = 26.0 * ease_out_cubic(active_t);
                        p.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(rect.left() - 10.0, rect.center().y - bar_h / 2.0),
                                Vec2::new(3.0, bar_h),
                            ),
                            CornerRadius::same(2),
                            tint(col_accent(), (255.0 * active_t) as u8),
                        );
                    }
                    nav_icon(
                        &p,
                        Pos2::new(rect.center().x, rect.top() + 21.0),
                        tab.index() as u8,
                        color,
                    );
                    p.text(
                        Pos2::new(rect.center().x, rect.top() + 41.0),
                        Align2::CENTER_CENTER,
                        tab.title().to_uppercase(),
                        mono_id(7.2),
                        lerp_color(col_faint(), col_accent(), active_t),
                    );
                    if tab == Tab::Settings && self.update_available().is_some() {
                        let dot = Pos2::new(rect.right() - 8.0, rect.top() + 8.0);
                        p.circle_filled(dot, 3.0, col_accent());
                        p.circle_stroke(dot, 5.2, Stroke::new(1.0, tint(col_accent(), 120)));
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        self.goto(tab);
                    }
                    y += 60.0;
                }

                // bottom live beacon
                let now = ctx.input(|i| i.time) as f32;
                let by = full.bottom() - 34.0;
                let (_, label, col) = self.connect_status();
                pulse_dot(
                    ui.painter(),
                    Pos2::new(full.center().x, by - 9.0),
                    col,
                    if self.loading { now * 2.2 } else { now },
                );
                ui.painter().text(
                    Pos2::new(full.center().x, by + 8.0),
                    Align2::CENTER_CENTER,
                    label,
                    mono_id(6.8),
                    col,
                );
            });
    }

    fn header(&mut self, root: &mut Ui) {
        let ctx = root.ctx().clone();
        Panel::top("header")
            .exact_size(HEADER_H)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(col_surface())
                    .inner_margin(Margin::symmetric(18, 0)),
            )
            .show(root, |ui| {
                let rect = ui.available_rect_before_wrap();
                // bottom hairline
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom() - 0.5,
                    Stroke::new(1.0, col_rule()),
                );
                let now = Local::now();
                let (conn, label, col) = self.connect_status();
                let online = conn == Conn::Online;
                let now_f = ctx.input(|i| i.time) as f32;

                // Left: tab title + kicker
                let title = self.tab.title();
                let kicker = self.tab.kicker(&self.snap);
                ui.painter().text(
                    Pos2::new(rect.left() + 4.0, rect.top() + 23.0),
                    Align2::LEFT_CENTER,
                    title,
                    disp(21.0, col_text()),
                    col_text(),
                );
                let title_w = ui
                    .painter()
                    .layout_no_wrap(title.to_string(), disp(21.0, col_text()), col_text())
                    .size()
                    .x;
                let kicker_x = rect.left() + 16.0 + title_w;
                let kicker_room = (rect.right() - 404.0 - kicker_x).max(0.0);
                if kicker_room > 48.0 {
                    ui.painter().text(
                        Pos2::new(kicker_x, rect.top() + 25.0),
                        Align2::LEFT_CENTER,
                        truncate(&kicker, fit_chars(kicker_room, 8.0)),
                        mono_id(8.0),
                        col_faint(),
                    );
                }

                // Right cluster built right-to-left using a fixed-width strip.
                let mut right = rect.right();
                // Refresh ring
                let total = Duration::from_secs(self.cfg.refresh_secs.max(5));
                let elapsed = self
                    .last_fetch
                    .map(|t| t.elapsed().as_secs_f32())
                    .unwrap_or(0.0);
                let progress = (elapsed / total.as_secs_f32()).clamp(0.0, 1.0);
                let ring_rect = Rect::from_min_size(
                    Pos2::new(right - 34.0, rect.center().y - 17.0),
                    Vec2::splat(34.0),
                );
                let ring_resp =
                    ui.interact(ring_rect, ui.scope_id().with("refresh_ring"), Sense::click());
                let p = ui.painter_at(ring_rect);
                let c = ring_rect.center();
                if ring_resp.hovered() {
                    p.circle_filled(c, 16.0, col_card_hi());
                }
                p.circle_stroke(c, 13.0, Stroke::new(1.2, col_rule()));
                if self.loading {
                    let a = now_f * 5.5;
                    draw_arc(&p, c, 13.0, a, a + 2.1, Stroke::new(1.8, col_accent()));
                    draw_arc(
                        &p,
                        c,
                        13.0,
                        a + 2.8,
                        a + 3.4,
                        Stroke::new(1.8, tint(col_accent(), 90)),
                    );
                } else {
                    let frac = 1.0 - progress;
                    if frac > 0.01 {
                        draw_arc(
                            &p,
                            c,
                            13.0,
                            -std::f32::consts::FRAC_PI_2,
                            -std::f32::consts::FRAC_PI_2 + frac * std::f32::consts::TAU,
                            Stroke::new(1.8, col_accent()),
                        );
                    }
                    let ic = if ring_resp.hovered() {
                        col_accent()
                    } else {
                        col_text()
                    };
                    draw_arc(&p, c, 5.2, 0.7, 5.1, Stroke::new(1.4, ic));
                    let tip = c + Vec2::new(5.1f32.cos(), 5.1f32.sin()) * 5.2;
                    p.circle_filled(tip, 1.5, ic);
                }
                if ring_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if ring_resp.clicked() {
                    self.refresh();
                }
                ring_resp.on_hover_text(format!(
                    "Refresh now (R)  ·  auto every {}s",
                    self.cfg.refresh_secs
                ));
                right = ring_rect.left() - 10.0;

                // Clock block
                let clock_w = 96.0;
                let clock_rect = Rect::from_min_size(
                    Pos2::new(right - clock_w, rect.center().y - 16.0),
                    Vec2::new(clock_w, 32.0),
                );
                let p = ui.painter_at(clock_rect);
                p.text(
                    Pos2::new(clock_rect.right(), clock_rect.top() + 10.0),
                    Align2::RIGHT_CENTER,
                    now.format("%H:%M:%S").to_string(),
                    mono_id(16.0),
                    col_text(),
                );
                p.text(
                    Pos2::new(clock_rect.right(), clock_rect.top() + 25.0),
                    Align2::RIGHT_CENTER,
                    now.format("%a, %d %b %Y").to_string().to_uppercase(),
                    mono_id(7.4),
                    col_faint(),
                );
                right = clock_rect.left() - 14.0;

                // Live status block
                let status_w = 104.0;
                let status_rect = Rect::from_min_size(
                    Pos2::new(right - status_w, rect.center().y - 14.0),
                    Vec2::new(status_w, 28.0),
                );
                let p = ui.painter_at(status_rect);
                pulse_dot(
                    &p,
                    Pos2::new(status_rect.left() + 8.0, status_rect.center().y),
                    col,
                    if self.loading { now_f * 2.4 } else { now_f },
                );
                p.text(
                    Pos2::new(status_rect.left() + 20.0, status_rect.center().y - 4.0),
                    Align2::LEFT_CENTER,
                    label,
                    mono_id(8.8),
                    col,
                );
                let sub = if online {
                    let rtt = if self.snap.gateway_latency_ms > 0 {
                        self.snap.gateway_latency_ms
                    } else {
                        self.snap.latency_ms
                    };
                    format!(
                        "{rtt} ms  /  {}",
                        self.snap
                            .health
                            .as_ref()
                            .and_then(|h| h.version.as_deref())
                            .map(|v| format!("v{v}"))
                            .unwrap_or_else(|| "-".into())
                    )
                } else {
                    "no upstream".to_string()
                };
                p.text(
                    Pos2::new(status_rect.left() + 20.0, status_rect.center().y + 7.0),
                    Align2::LEFT_CENTER,
                    sub,
                    mono_id(7.0),
                    col_faint(),
                );
                right = status_rect.left() - 14.0;

                // Auto refresh switch + label
                let auto_rect = Rect::from_min_size(
                    Pos2::new(right - 112.0, rect.center().y - 14.0),
                    Vec2::new(112.0, 28.0),
                );
                let auto_resp =
                    ui.interact(auto_rect, ui.scope_id().with("auto_refresh"), Sense::click());
                let p = ui.painter_at(auto_rect);
                p.text(
                    Pos2::new(auto_rect.left(), auto_rect.center().y - 5.0),
                    Align2::LEFT_CENTER,
                    "AUTO REFRESH",
                    mono_id(7.4),
                    col_faint(),
                );
                p.text(
                    Pos2::new(auto_rect.left(), auto_rect.center().y + 7.0),
                    Align2::LEFT_CENTER,
                    format!("every {}s", self.cfg.refresh_secs),
                    mono_id(9.2),
                    lerp_color(
                        col_dim(),
                        col_accent(),
                        anim_bool(
                            ui.ctx(),
                            ui.scope_id().with("auto_switch_label"),
                            self.cfg.auto_refresh,
                            0.18,
                        ),
                    ),
                );
                let track = Rect::from_min_size(
                    Pos2::new(auto_rect.right() - 30.0, auto_rect.center().y - 7.0),
                    Vec2::new(28.0, 14.0),
                );
                let on = self.cfg.auto_refresh;
                let on_t = anim_bool(ui.ctx(), ui.scope_id().with("auto_switch"), on, 0.18);
                let track_fill = lerp_color(col_card(), tint(col_accent(), 60), on_t);
                p.rect_filled(track, CornerRadius::same(7), track_fill);
                p.rect_stroke(
                    track,
                    CornerRadius::same(7),
                    Stroke::new(1.0, lerp_color(col_rule(), col_accent_dim(), on_t)),
                    egui::StrokeKind::Inside,
                );
                let knob_x = track.left() + 8.0 + (track.width() - 16.0) * on_t;
                p.circle_filled(
                    Pos2::new(knob_x, track.center().y),
                    4.4,
                    lerp_color(col_dim(), col_accent(), on_t),
                );
                if auto_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if auto_resp.clicked() {
                    self.cfg.auto_refresh = !self.cfg.auto_refresh;
                    self.draft.auto_refresh = self.cfg.auto_refresh;
                    let _ = self.cfg.save();
                }
            });
    }

    fn toast_overlay(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.toast else { return };
        let ttl = t.ttl.as_secs_f32();
        let age = t.born.elapsed().as_secs_f32();
        if age >= ttl {
            self.toast = None;
            return;
        }
        // Fade out during the last 0.35s and slide up on entry.
        let fade = ((ttl - age) / 0.35).clamp(0.0, 1.0);
        let enter = (age / 0.18).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - enter).powi(3);
        let kind = t.kind;
        let accent = kind.accent();
        let title = t.title.clone();
        let body = t.body.clone();
        let action = t.action;
        let width = 388.0_f32.min((ctx.content_rect().width() - 32.0).max(260.0));
        let mut dismissed = false;
        let mut chosen: Option<ToastAction> = None;

        egui::Area::new(egui::Id::unique("toast"))
            .anchor(
                Align2::RIGHT_BOTTOM,
                Vec2::new(-16.0, -16.0 + (1.0 - ease) * 10.0),
            )
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let popup = col_card_hi();
                let toast_bg = Color32::from_rgba_unmultiplied(
                    popup.r(),
                    popup.g(),
                    popup.b(),
                    (250.0 * fade) as u8,
                );
                Frame::new()
                    .fill(toast_bg)
                    .stroke(Stroke::new(1.0, tint(accent, (150.0 * fade) as u8)))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin {
                        left: 13,
                        right: 8,
                        top: 11,
                        bottom: 11,
                    })
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.horizontal(|ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                            paint_toast_icon(ui.painter(), icon_rect, kind, accent, fade);
                            ui.add_space(3.0);
                            ui.vertical(|ui| {
                                ui.set_width((width - 82.0).max(160.0));
                                ui.label(
                                    egui::RichText::new(title.clone())
                                        .family(egui::FontFamily::Proportional)
                                        .size(13.4)
                                        .color(tint(col_text(), (255.0 * fade) as u8)),
                                );
                                ui.add_space(2.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(body.clone())
                                            .family(egui::FontFamily::Proportional)
                                            .size(11.2)
                                            .color(tint(col_dim(), (255.0 * fade) as u8)),
                                    )
                                    .wrap(),
                                );
                            });
                            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                let p = ui.painter_at(r);
                                if resp.hovered() {
                                    p.circle_filled(
                                        r.center(),
                                        10.0,
                                        tint(col_card_hi(), (255.0 * fade) as u8),
                                    );
                                }
                                let c = r.center();
                                let s = 3.6;
                                let col = if resp.hovered() {
                                    tint(col_text(), (255.0 * fade) as u8)
                                } else {
                                    tint(col_faint(), (255.0 * fade) as u8)
                                };
                                p.line_segment(
                                    [c + Vec2::new(-s, -s), c + Vec2::new(s, s)],
                                    Stroke::new(1.4, col),
                                );
                                p.line_segment(
                                    [c + Vec2::new(s, -s), c + Vec2::new(-s, s)],
                                    Stroke::new(1.4, col),
                                );
                                if resp.clicked() {
                                    dismissed = true;
                                }
                                resp.on_hover_text("Dismiss");
                            });
                        });
                        if action.is_some() {
                            ui.add_space(7.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let label = match action.unwrap() {
                                    ToastAction::OpenSettings => "OPEN SETTINGS",
                                    ToastAction::Retry => "RETRY NOW",
                                };
                                if crate::views::ghost_button(ui, label, false).clicked() {
                                    chosen = action;
                                }
                                ui.label(
                                    egui::RichText::new("NEEDS ATTENTION")
                                        .family(egui::FontFamily::Monospace)
                                        .size(7.2)
                                        .color(tint(accent, (210.0 * fade) as u8)),
                                );
                            });
                        }
                    });
            });

        if dismissed {
            self.toast = None;
        } else if let Some(act) = chosen {
            self.toast = None;
            match act {
                ToastAction::OpenSettings => self.open_settings(),
                ToastAction::Retry => self.refresh(),
            }
        }
    }

    fn update_modal(&mut self, ctx: &egui::Context) {
        if !self.update_popup {
            return;
        }
        let Some(info) = self.update_available().cloned() else {
            self.update_popup = false;
            return;
        };
        let current = update::current_version().to_string();
        let mut action_url: Option<String> = None;
        let mut dismiss = false;
        let frame = Frame::new()
            .fill(col_popup())
            .stroke(Stroke::new(1.0, col_rule()))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(22))
            .shadow(egui::epaint::Shadow {
                offset: [0, 10],
                blur: 34,
                spread: 0,
                color: Color32::from_black_alpha(if col_ink().a() < 255 { 110 } else { 85 }),
            });
        let modal = egui::Modal::new(egui::Id::unique("update_modal"))
            .backdrop_color(Color32::from_black_alpha(if col_ink().a() < 255 {
                120
            } else {
                130
            }))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                    let p = ui.painter_at(r);
                    let c = r.center();
                    p.circle_filled(c, 22.0, tint(col_accent(), 26));
                    p.circle_stroke(c, 22.0, Stroke::new(1.0, tint(col_accent(), 130)));
                    p.line_segment(
                        [c + Vec2::new(0.0, 6.5), c + Vec2::new(0.0, -6.0)],
                        Stroke::new(1.9, col_accent()),
                    );
                    p.line_segment(
                        [c + Vec2::new(-4.6, -1.4), c + Vec2::new(0.0, -6.0)],
                        Stroke::new(1.9, col_accent()),
                    );
                    p.line_segment(
                        [c + Vec2::new(4.6, -1.4), c + Vec2::new(0.0, -6.0)],
                        Stroke::new(1.9, col_accent()),
                    );
                    p.line_segment(
                        [c + Vec2::new(-5.0, 8.0), c + Vec2::new(5.0, 8.0)],
                        Stroke::new(1.4, tint(col_accent(), 150)),
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(mono("UPDATE AVAILABLE", 8.8, col_accent()));
                        ui.add_space(1.0);
                        ui.label(
                            egui::RichText::new(format!("Mem0 Monitor v{}", info.version))
                                .font(disp(21.0, col_text()))
                                .color(col_text()),
                        );
                    });
                });
                ui.add_space(10.0);
                let released = info
                    .published_at
                    .as_deref()
                    .and_then(|s| s.get(0..10))
                    .map(|d| format!("  ·  released {d}"))
                    .unwrap_or_default();
                ui.add(
                    egui::Label::new(body(
                        format!(
                            "You are on v{current}{released}. A newer build is ready on GitHub."
                        ),
                        12.0,
                        col_dim(),
                    ))
                    .wrap(),
                );
                ui.add_space(10.0);
                hairline_modal(ui);
                if !info.notes.is_empty() {
                    ui.add_space(8.0);
                    ui.label(mono("WHAT'S NEW", 8.2, col_faint()));
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(col_ink())
                        .stroke(Stroke::new(1.0, col_rule_soft()))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::same(11))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            egui::ScrollArea::vertical()
                                .id_salt("update_notes_scroll")
                                .max_height(190.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(info.notes.clone())
                                            .family(egui::FontFamily::Proportional)
                                            .size(11.6)
                                            .color(col_dim()),
                                    );
                                });
                        });
                }
                ui.add_space(12.0);
                // Native download progress / result panel.
                let mut dl_msi = false;
                let mut dl_zip = false;
                let mut close_later = false;
                let mut launch_ready: Option<std::path::PathBuf> = None;
                let mut reveal_ready: Option<std::path::PathBuf> = None;
                let mut close_app = false;
                let is_busy = matches!(self.update_dl, UpdateDownload::Downloading { .. });
                match &self.update_dl {
                    UpdateDownload::Idle => {}
                    UpdateDownload::Downloading { is_msi, downloaded, total } => {
                        let mb_done = *downloaded as f64 / (1024.0 * 1024.0);
                        let label = match total {
                            Some(t) if *t > 0 => {
                                let pct = (*downloaded as f64 / *t as f64 * 100.0).clamp(0.0, 100.0);
                                let mb_tot = *t as f64 / (1024.0 * 1024.0);
                                format!("Downloading {} ... {mb_done:.2} / {mb_tot:.2} MB ({pct:.0}%)", if *is_msi { "MSI" } else { "ZIP" })
                            }
                            _ => format!("Downloading {} ... {mb_done:.2} MB", if *is_msi { "MSI" } else { "ZIP" }),
                        };
                        ui.label(mono(label, 8.6, col_accent()));
                        ui.add_space(4.0);
                        let frac = total
                            .filter(|&t| t > 0)
                            .map(|t| (*downloaded as f32 / t as f32).clamp(0.0, 1.0))
                            .unwrap_or(0.5);
                        ui.add(egui::ProgressBar::new(frac).fill(col_accent()).desired_height(6.0));
                        ui.add_space(8.0);
                    }
                    UpdateDownload::Ready { path, is_msi, launched } => {
                        ui.label(mono(
                            if *is_msi && *launched {
                                format!("VERIFIED & LAUNCHED: {}", path.display())
                            } else {
                                format!("DOWNLOADED & VERIFIED: {}", path.display())
                            },
                            8.4,
                            col_mint(),
                        ));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if *is_msi {
                                if primary_button(ui, "CLOSE TO FINISH").clicked() {
                                    close_app = true;
                                }
                                if crate::views::ghost_button(ui, "RELAUNCH MSI", false).clicked() {
                                    launch_ready = Some(path.clone());
                                }
                            } else if primary_button(ui, "OPEN FOLDER").clicked() {
                                reveal_ready = Some(path.clone());
                            }
                        });
                        ui.add_space(8.0);
                    }
                    UpdateDownload::Failed(err) => {
                        ui.add(egui::Label::new(mono(format!("Download failed: {err}"), 8.4, col_red())).wrap());
                        ui.add_space(6.0);
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if info.msi_url.is_some() {
                        if ui
                            .add_enabled(!is_busy, |ui: &mut Ui| {
                                primary_button(ui, if is_busy { "DOWNLOADING..." } else { "INSTALL UPDATE" })
                            })
                            .clicked()
                        {
                            dl_msi = true;
                        }
                    } else if primary_button(ui, "OPEN RELEASE PAGE").clicked() {
                        action_url = Some(info.html_url.clone());
                    }
                    if info.zip_url.is_some()
                        && ui
                            .add_enabled(!is_busy, |ui: &mut Ui| {
                                crate::views::ghost_button(ui, "DOWNLOAD ZIP", false)
                            })
                            .clicked()
                    {
                        dl_zip = true;
                    }
                    if matches!(self.update_dl, UpdateDownload::Failed(_))
                        && crate::views::ghost_button(ui, "BROWSER", false).clicked()
                    {
                        action_url = Some(info.html_url.clone());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if crate::views::ghost_button(ui, "SKIP", false).clicked() {
                            dismiss = true;
                        }
                        if crate::views::ghost_button(ui, "LATER", false).clicked() {
                            close_later = true;
                        }
                    });
                });
                if dl_msi {
                    self.start_update_download(true);
                }
                if dl_zip {
                    self.start_update_download(false);
                }
                if let Some(p) = launch_ready {
                    let _ = update::launch_msi(&p);
                }
                if let Some(p) = reveal_ready {
                    update::reveal_file(&p);
                }
                if close_app {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if close_later {
                    self.update_popup = false;
                }
            });
        if let Some(url) = action_url {
            if update::is_web_url(&url) {
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
        }
        if dismiss {
            self.dismiss_update();
        } else if modal.should_close() && !matches!(self.update_dl, UpdateDownload::Downloading { .. }) {
            self.update_popup = false;
        }
    }
}

fn hairline_modal(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter_at(rect).hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, col_rule_soft()),
    );
}

fn paint_toast_icon(p: &egui::Painter, rect: Rect, kind: ToastKind, accent: Color32, fade: f32) {
    let c = rect.center();
    let a = |alpha: f32| tint(accent, (alpha * fade) as u8);
    p.circle_filled(c, 12.0, a(30.0));
    p.circle_stroke(c, 12.0, Stroke::new(1.0, a(135.0)));
    let col = a(255.0);
    match kind {
        ToastKind::Success => {
            p.line_segment(
                [c + Vec2::new(-5.0, 0.2), c + Vec2::new(-1.5, 3.8)],
                Stroke::new(1.8, col),
            );
            p.line_segment(
                [c + Vec2::new(-1.5, 3.8), c + Vec2::new(5.2, -3.6)],
                Stroke::new(1.8, col),
            );
        }
        ToastKind::Info => {
            p.circle_filled(c + Vec2::new(0.0, -4.4), 1.35, col);
            p.line_segment(
                [c + Vec2::new(0.0, -1.2), c + Vec2::new(0.0, 5.0)],
                Stroke::new(1.8, col),
            );
        }
        ToastKind::Warning => {
            p.line_segment(
                [c + Vec2::new(0.0, -5.4), c + Vec2::new(0.0, 1.0)],
                Stroke::new(1.9, col),
            );
            p.circle_filled(c + Vec2::new(0.0, 4.6), 1.4, col);
        }
        ToastKind::Error => {
            let s = 4.2;
            p.line_segment(
                [c + Vec2::new(-s, -s), c + Vec2::new(s, s)],
                Stroke::new(1.8, col),
            );
            p.line_segment(
                [c + Vec2::new(s, -s), c + Vec2::new(-s, s)],
                Stroke::new(1.8, col),
            );
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.theme.is_transparent() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            col_ink().to_normalized_gamma_f32()
        }
    }

    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.tick_theme();
        self.poll_worker();
        self.poll_graph();
        self.poll_intel();
        self.poll_review();
        self.poll_dreaming();
        self.poll_context();
        self.poll_ping();
        self.poll_ops();
        self.poll_update();
        self.poll_update_download();
        self.keys(&ctx);
        self.auto_refresh_tick();

        self.left_rail(root);
        self.header(root);

        if let Some(id) = self.selected_memory.clone() {
            if self.snap.memories.iter().any(|m| m.id == id) {
                Panel::right("memory_detail")
                    .exact_size(380.0)
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(
                        Frame::new()
                            .fill(col_surface())
                            .inner_margin(Margin::same(0)),
                    )
                    .show(root, |ui| {
                        views::memory_drawer(self, ui);
                    });
            } else {
                self.selected_memory = None;
            }
        } else if let Some(id) = self.selected_request.clone() {
            if self.snap.requests.iter().any(|r| r.id == id) {
                Panel::right("request_detail")
                    .exact_size(360.0)
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(
                        Frame::new()
                            .fill(col_surface())
                            .inner_margin(Margin::same(0)),
                    )
                    .show(root, |ui| {
                        views::requests::request_drawer(self, ui);
                    });
            } else {
                self.selected_request = None;
            }
        } else if let Some((kind, id)) = self.selected_entity.clone() {
            if self
                .snap
                .entities
                .iter()
                .any(|e| e.id == id && e.kind.as_deref().unwrap_or("node") == kind.as_str())
            {
                Panel::right("entity_detail")
                    .exact_size(360.0)
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(
                        Frame::new()
                            .fill(col_surface())
                            .inner_margin(Margin::same(0)),
                    )
                    .show(root, |ui| {
                        views::entity_drawer(self, ui);
                    });
            } else {
                self.selected_entity = None;
            }
        }

        let tab_t = match self.tab_anim_start {
            Some(st) => {
                let raw = st.elapsed().as_secs_f32() / 0.24;
                if raw >= 1.0 {
                    self.tab_anim_start = None;
                    1.0
                } else {
                    ease_out_cubic(raw)
                }
            }
            None => 1.0,
        };
        let slide_top = ((1.0 - tab_t) * 10.0).round() as i8;

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(col_ink())
                    .inner_margin(Margin { left: 0, right: 0, top: slide_top, bottom: 0 }),
            )
            .show(root, |ui| {
                let panel_rect = ui.max_rect();
                match self.tab {
                    Tab::Overview => views::overview(self, ui),
                    Tab::Memories => views::memories(self, ui),
                    Tab::Requests => views::requests(self, ui),
                    Tab::Entities => views::entities(self, ui),
                    Tab::Intel => views::intel(self, ui),
                    Tab::Settings => views::settings(self, ui),
                }
                if tab_t < 0.999 {
                    let vp = ui.ctx().layer_painter(egui::LayerId::new(
                        egui::Order::Foreground,
                        egui::Id::unique("tab_transition_veil"),
                    ));
                    let veil_alpha = ((1.0 - tab_t) * 155.0) as u8;
                    vp.rect_filled(panel_rect, CornerRadius::ZERO, tint(col_ink(), veil_alpha));
                    let line_w = panel_rect.width() * (0.18 + 0.82 * tab_t);
                    vp.rect_filled(
                        Rect::from_min_size(panel_rect.left_top(), Vec2::new(line_w, 2.0)),
                        CornerRadius::ZERO,
                        tint(col_accent(), ((1.0 - tab_t) * 210.0) as u8),
                    );
                }
            });

        let now = ctx.input(|i| i.time) as f32;
        let visible = self.is_visible();
        if visible && self.cfg.ambient_motion {
            ambient::paint(&ctx, self.theme, now);
        }
        self.update_modal(&ctx);
        self.toast_overlay(&ctx);

        // Repaint budget: animate only when something is actually moving.
        if self.tab_anim_start.is_some() || self.theme_anim.is_some() {
            ctx.request_repaint();
        } else if self.loading {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else if !visible {
            ctx.request_repaint_after(Duration::from_millis(1000));
        } else if self.cfg.ambient_motion && self.theme.ambient() != AmbientKind::None {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(320));
        }
    }
}
