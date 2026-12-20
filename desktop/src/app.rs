use crate::api;
use crate::config::Config;
use crate::model::*;
use crate::theme::*;
use crate::views;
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
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Overview,
        Tab::Memories,
        Tab::Requests,
        Tab::Entities,
        Tab::Settings,
    ];
    pub fn index(self) -> usize {
        match self {
            Tab::Overview => 0,
            Tab::Memories => 1,
            Tab::Requests => 2,
            Tab::Entities => 3,
            Tab::Settings => 4,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Memories => "Memories",
            Tab::Requests => "Requests",
            Tab::Entities => "Entities",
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
            Tab::Entities => format!("{} TRACKED ENTITIES", snap.entities.len()),
            Tab::Settings => "GATEWAY, VPS TELEMETRY & REFRESH".to_string(),
        }
    }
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
            ToastKind::Success => MINT,
            ToastKind::Info => CYAN,
            ToastKind::Warning => GOLD,
            ToastKind::Error => RED,
        }
    }
}

pub struct App {
    pub cfg: Config,
    pub draft: Config,
    pub draft_refresh: String,
    pub snap: Snapshot,
    pub loading: bool,
    pub rx: Option<mpsc::Receiver<Snapshot>>,
    pub tab: Tab,
    pub last_fetch: Option<Instant>,
    pub started: Instant,
    pub toast: Option<Toast>,
    pub last_error_key: Option<String>,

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

    // Entities view state
    pub ent_search: String,
    pub ent_kind: String,
    pub ent_sort: EntSort,
    pub ent_page: usize,

    // Detail drawer
    pub selected_memory: Option<String>,
    pub selected_request: Option<String>,
    pub selected_entity: Option<String>,
    pub show_secret: bool,
    pub focus_search: bool,
    pub focus_gateway: bool,
    pub boot_anim: f32,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install(&cc.egui_ctx);
        let cfg = Config::load();
        let draft_refresh = cfg.refresh_secs.to_string();
        let first_run = cfg.gateway_url.trim().is_empty();
        let mut app = Self {
            draft: cfg.clone(),
            draft_refresh,
            cfg,
            snap: Snapshot::default(),
            loading: false,
            rx: None,
            tab: if first_run {
                Tab::Settings
            } else {
                Tab::Overview
            },
            last_fetch: None,
            started: Instant::now(),
            toast: None,
            last_error_key: None,
            mem_search: String::new(),
            mem_user: String::new(),
            mem_agent: String::new(),
            mem_app: String::new(),
            mem_sort: MemSort::Newest,
            mem_page: 0,
            req_search: String::new(),
            req_method: String::new(),
            req_status: String::new(),
            req_sort: ReqSort::Newest,
            req_page: 0,
            ent_search: String::new(),
            ent_kind: String::new(),
            ent_sort: EntSort::MostMemories,
            ent_page: 0,
            selected_memory: None,
            selected_request: None,
            selected_entity: None,
            show_secret: false,
            focus_search: false,
            focus_gateway: first_run,
            boot_anim: 0.0,
        };
        app.refresh();
        app
    }

    pub fn refresh(&mut self) {
        if self.loading {
            return;
        }
        self.loading = true;
        let cfg = self.cfg.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let snap = api::fetch_snapshot(&cfg);
            let _ = tx.send(snap);
        });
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
        self.selected_memory = None;
        self.selected_request = None;
        self.selected_entity = None;
        match tab {
            Tab::Settings => {
                self.draft = self.cfg.clone();
                self.draft_refresh = self.cfg.refresh_secs.to_string();
            }
            Tab::Memories => self.mem_page = 0,
            Tab::Requests => self.req_page = 0,
            Tab::Entities => self.ent_page = 0,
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
        if !next.gateway_url.starts_with("https://") && !next.gateway_url.starts_with("http://") {
            self.focus_gateway = true;
            self.toast_warning(
                "Invalid gateway URL",
                "The URL must start with https:// or http:// and point at your gateway.",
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
        if !next.instabox_api_base.is_empty()
            && !next.instabox_api_base.starts_with("https://")
            && !next.instabox_api_base.starts_with("http://")
        {
            self.toast_warning(
                "Invalid InstaBox API base",
                "Leave it blank for the default https://api.instabox.sh, or start it with https://.",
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
                } else {
                    format!("Reconnecting with the new settings. {}", path.display())
                };
                self.toast_success("Configuration saved", detail);
                self.refresh();
            }
            Err(err) => {
                self.toast_error("Could not save configuration", err);
            }
        }
    }

    pub fn connect_status(&self) -> (Conn, &'static str, Color32) {
        let conn = self.snap.conn.unwrap_or(Conn::Unknown);
        match conn {
            Conn::Online => (conn, "ONLINE", LIME),
            Conn::AuthError => (conn, "AUTH ERROR", GOLD),
            Conn::Offline => (conn, "OFFLINE", RED),
            Conn::Unknown => (conn, "SYNCING", DIM),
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
        if lower.contains("gateway url is not configured")
            || self.cfg.trimmed_gateway().is_empty()
        {
            self.toast_warning(
                "Connect your gateway",
                "Enter your gateway URL and API key in Settings (5) to start syncing.",
                Some(ToastAction::OpenSettings),
            );
        } else if self.snap.conn == Some(Conn::AuthError) {
            self.toast_warning(
                "Authentication failed",
                first,
                Some(ToastAction::OpenSettings),
            );
        } else if self.snap.conn == Some(Conn::Offline) {
            self.toast_error("Gateway unreachable", first);
        } else if errs.len() > 1 {
            self.toast_warning(
                format!("{} sync issues", errs.len()),
                format!("{first}  (+{} more — see Overview)", errs.len() - 1),
                None,
            );
        } else {
            self.toast_warning("Sync issue", first, None);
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
                self.boot_anim = 0.0;
                self.handle_fetch_errors();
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

    fn keys(&mut self, ctx: &egui::Context) {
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
            self.goto(Tab::Settings);
        } else if pressed(egui::Key::R) {
            self.refresh();
        } else if pressed(egui::Key::Slash) {
            self.goto(Tab::Memories);
            self.focus_search = true;
        } else if pressed(egui::Key::Escape) {
            self.selected_memory = None;
            self.selected_request = None;
            self.selected_entity = None;
        }
    }

    fn auto_refresh_tick(&mut self) {
        if !self.cfg.auto_refresh || self.loading {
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
            .frame(Frame::new().fill(INK).inner_margin(Margin::same(0)))
            .show(root, |ui| {
                let full = ui.available_rect_before_wrap();
                let p = ui.painter();
                // brand block
                brand_glyph(p, Pos2::new(full.center().x, full.top() + 30.0), LIME);
                p.text(
                    Pos2::new(full.center().x, full.top() + 56.0),
                    Align2::CENTER_CENTER,
                    "MEM0",
                    mono_id(9.2),
                    TEXT,
                );
                p.text(
                    Pos2::new(full.center().x, full.top() + 67.0),
                    Align2::CENTER_CENTER,
                    "MONITOR",
                    mono_id(6.8),
                    FAINT,
                );
                p.vline(
                    full.left() + RAIL_W - 0.5,
                    full.y_range(),
                    Stroke::new(1.0, RULE_SOFT),
                );

                let mut y = full.top() + 92.0;
                for tab in Tab::ALL {
                    let rect = Rect::from_min_size(
                        Pos2::new(full.left() + 10.0, y),
                        Vec2::new(RAIL_W - 20.0, 54.0),
                    );
                    let resp = ui.interact(
                        rect,
                        ui.id().with(("nav", tab.index())),
                        Sense::click(),
                    );
                    let active = self.tab == tab;
                    let hovered = resp.hovered();
                    let color = if active {
                        LIME
                    } else if hovered {
                        TEXT
                    } else {
                        DIM
                    };
                    let p = ui.painter_at(rect);
                    if active {
                        p.rect_filled(rect, CornerRadius::same(6), CARD);
                        p.rect_stroke(
                            rect,
                            CornerRadius::same(6),
                            Stroke::new(1.0, RULE),
                            egui::StrokeKind::Inside,
                        );
                        p.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(rect.left() - 10.0, rect.top() + 14.0),
                                Vec2::new(3.0, 26.0),
                            ),
                            CornerRadius::same(1),
                            LIME,
                        );
                    } else if hovered {
                        p.rect_filled(rect, CornerRadius::same(6), SURFACE);
                    }
                    nav_icon(&p, Pos2::new(rect.center().x, rect.top() + 21.0), tab.index() as u8, color);
                    p.text(
                        Pos2::new(rect.center().x, rect.top() + 41.0),
                        Align2::CENTER_CENTER,
                        tab.title().to_uppercase(),
                        mono_id(7.2),
                        if active { LIME } else { FAINT },
                    );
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
                    .fill(SURFACE)
                    .inner_margin(Margin::symmetric(18, 0)),
            )
            .show(root, |ui| {
                let rect = ui.available_rect_before_wrap();
                // bottom hairline
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom() - 0.5,
                    Stroke::new(1.0, RULE),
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
                    disp(21.0, TEXT),
                    TEXT,
                );
                let title_w = ui
                    .painter()
                    .layout_no_wrap(title.to_string(), disp(21.0, TEXT), TEXT)
                    .size()
                    .x;
                ui.painter().text(
                    Pos2::new(rect.left() + 16.0 + title_w, rect.top() + 25.0),
                    Align2::LEFT_CENTER,
                    kicker,
                    mono_id(8.0),
                    FAINT,
                );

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
                let ring_resp = ui.interact(
                    ring_rect,
                    ui.id().with("refresh_ring"),
                    Sense::click(),
                );
                let p = ui.painter_at(ring_rect);
                let c = ring_rect.center();
                if ring_resp.hovered() {
                    p.circle_filled(c, 16.0, CARD_HI);
                }
                p.circle_stroke(c, 13.0, Stroke::new(1.2, RULE));
                if self.loading {
                    let a = now_f * 5.5;
                    draw_arc(&p, c, 13.0, a, a + 2.1, Stroke::new(1.8, LIME));
                    draw_arc(&p, c, 13.0, a + 2.8, a + 3.4, Stroke::new(1.8, tint(LIME, 90)));
                } else {
                    let frac = 1.0 - progress;
                    if frac > 0.01 {
                        draw_arc(
                            &p,
                            c,
                            13.0,
                            -std::f32::consts::FRAC_PI_2,
                            -std::f32::consts::FRAC_PI_2 + frac * std::f32::consts::TAU,
                            Stroke::new(1.8, LIME),
                        );
                    }
                    let ic = if ring_resp.hovered() { LIME } else { TEXT };
                    draw_arc(&p, c, 5.2, 0.7, 5.1, Stroke::new(1.4, ic));
                    let tip = c + Vec2::new(5.1f32.cos(), 5.1f32.sin()) * 5.2;
                    p.circle_filled(tip, 1.5, ic);
                }
                if ring_resp.clicked() {
                    self.refresh();
                }
                ring_resp.on_hover_text(format!(
                    "Refresh now (R)  Â·  auto every {}s",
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
                    TEXT,
                );
                p.text(
                    Pos2::new(clock_rect.right(), clock_rect.top() + 25.0),
                    Align2::RIGHT_CENTER,
                    now.format("%a, %d %b %Y").to_string().to_uppercase(),
                    mono_id(7.4),
                    FAINT,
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
                    format!(
                        "{} ms  /  {}",
                        self.snap.latency_ms,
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
                    FAINT,
                );
                right = status_rect.left() - 14.0;

                // Auto refresh switch + label
                let auto_rect = Rect::from_min_size(
                    Pos2::new(right - 112.0, rect.center().y - 14.0),
                    Vec2::new(112.0, 28.0),
                );
                let auto_resp = ui.interact(
                    auto_rect,
                    ui.id().with("auto_refresh"),
                    Sense::click(),
                );
                let p = ui.painter_at(auto_rect);
                p.text(
                    Pos2::new(auto_rect.left(), auto_rect.center().y - 5.0),
                    Align2::LEFT_CENTER,
                    "AUTO REFRESH",
                    mono_id(7.4),
                    FAINT,
                );
                p.text(
                    Pos2::new(auto_rect.left(), auto_rect.center().y + 7.0),
                    Align2::LEFT_CENTER,
                    format!("every {}s", self.cfg.refresh_secs),
                    mono_id(9.2),
                    if self.cfg.auto_refresh { LIME } else { DIM },
                );
                let track = Rect::from_min_size(
                    Pos2::new(auto_rect.right() - 30.0, auto_rect.center().y - 7.0),
                    Vec2::new(28.0, 14.0),
                );
                let on = self.cfg.auto_refresh;
                if on {
                    p.rect_filled(track, CornerRadius::same(7), tint(LIME, 56));
                    p.rect_stroke(
                        track,
                        CornerRadius::same(7),
                        Stroke::new(1.0, LIME_DIM),
                        egui::StrokeKind::Inside,
                    );
                } else {
                    p.rect_filled(track, CornerRadius::same(7), CARD);
                    p.rect_stroke(
                        track,
                        CornerRadius::same(7),
                        Stroke::new(1.0, RULE),
                        egui::StrokeKind::Inside,
                    );
                }
                let knob_x = if on { track.right() - 8.0 } else { track.left() + 8.0 };
                p.circle_filled(
                    Pos2::new(knob_x, track.center().y),
                    4.2,
                    if on { LIME } else { DIM },
                );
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

        egui::Area::new(egui::Id::new("toast"))
            .anchor(
                Align2::RIGHT_BOTTOM,
                Vec2::new(-16.0, -16.0 + (1.0 - ease) * 10.0),
            )
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(
                        20,
                        25,
                        21,
                        (250.0 * fade) as u8,
                    ))
                    .stroke(Stroke::new(1.0, tint(accent, (125.0 * fade) as u8)))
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
                                        .color(tint(TEXT, (255.0 * fade) as u8)),
                                );
                                ui.add_space(2.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(body.clone())
                                            .family(egui::FontFamily::Proportional)
                                            .size(11.2)
                                            .color(tint(DIM, (255.0 * fade) as u8)),
                                    )
                                    .wrap(),
                                );
                            });
                            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                let p = ui.painter_at(r);
                                if resp.hovered() {
                                    p.circle_filled(r.center(), 10.0, tint(CARD_HI, (255.0 * fade) as u8));
                                }
                                let c = r.center();
                                let s = 3.6;
                                let col = if resp.hovered() {
                                    tint(TEXT, (255.0 * fade) as u8)
                                } else {
                                    tint(FAINT, (255.0 * fade) as u8)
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
}

fn paint_toast_icon(
    p: &egui::Painter,
    rect: Rect,
    kind: ToastKind,
    accent: Color32,
    fade: f32,
) {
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
    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.poll_worker();
        self.keys(&ctx);
        self.auto_refresh_tick();
        self.boot_anim = (self.boot_anim + 0.04).min(1.0);

        self.left_rail(root);
        self.header(root);

        if let Some(id) = self.selected_memory.clone() {
            if self.snap.memories.iter().any(|m| m.id == id) {
                Panel::right("memory_detail")
                    .exact_size(380.0)
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(Frame::new().fill(SURFACE).inner_margin(Margin::same(0)))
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
                    .frame(Frame::new().fill(SURFACE).inner_margin(Margin::same(0)))
                    .show(root, |ui| {
                        views::requests::request_drawer(self, ui);
                    });
            } else {
                self.selected_request = None;
            }
        } else if let Some(id) = self.selected_entity.clone() {
            if self.snap.entities.iter().any(|e| e.id == id) {
                Panel::right("entity_detail")
                    .exact_size(360.0)
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(Frame::new().fill(SURFACE).inner_margin(Margin::same(0)))
                    .show(root, |ui| {
                        views::entity_drawer(self, ui);
                    });
            } else {
                self.selected_entity = None;
            }
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(INK).inner_margin(Margin::same(0)))
            .show(root, |ui| match self.tab {
                Tab::Overview => views::overview(self, ui),
                Tab::Memories => views::memories(self, ui),
                Tab::Requests => views::requests(self, ui),
                Tab::Entities => views::entities(self, ui),
                Tab::Settings => views::settings(self, ui),
            });

        self.toast_overlay(&ctx);

        let now = ctx.input(|i| i.time) as f32;
        let blink = (now * 1.3).sin() > -0.2;
        if self.loading {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(if blink { 120 } else { 260 }));
        }
    }
}
