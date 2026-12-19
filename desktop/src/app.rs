use crate::api;
use crate::config::Config;
use crate::model::*;
use crate::theme::*;
use crate::views;
use chrono::Local;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Margin, Panel, Pos2, Rect, Sense, Stroke, Ui, Vec2,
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

pub struct Toast {
    pub message: String,
    pub color: Color32,
    pub born: Instant,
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
    pub boot_anim: f32,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install(&cc.egui_ctx);
        let cfg = Config::load();
        let draft_refresh = cfg.refresh_secs.to_string();
        let mut app = Self {
            draft: cfg.clone(),
            draft_refresh,
            cfg,
            snap: Snapshot::default(),
            loading: false,
            rx: None,
            tab: Tab::Overview,
            last_fetch: None,
            started: Instant::now(),
            toast: None,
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

    pub fn toast(&mut self, msg: impl Into<String>, color: Color32) {
        self.toast = Some(Toast {
            message: msg.into(),
            color,
            born: Instant::now(),
        });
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
        let parsed = self
            .draft_refresh
            .trim()
            .parse::<u64>()
            .unwrap_or(next.refresh_secs)
            .clamp(5, 3600);
        next.refresh_secs = parsed;
        self.draft_refresh = parsed.to_string();
        self.draft = next.clone();
        match next.save() {
            Ok(path) => {
                self.cfg = next;
                self.toast(format!("CONFIG SAVED  ->  {}", path.display()), MINT);
                self.refresh();
            }
            Err(err) => self.toast(err, RED),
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

    fn poll_worker(&mut self) {
        let result = self.rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(snap) = result {
            let errs = snap.errors.len();
            self.snap = snap;
            self.loading = false;
            self.rx = None;
            self.last_fetch = Some(Instant::now());
            self.boot_anim = 0.0;
            if errs > 0 {
                let msg = self
                    .snap
                    .errors
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Partial refresh".to_string());
                self.toast(format!("{errs} ISSUE(S): {msg}"), GOLD);
            }
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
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
                    let _ = self.cfg.save();
                }
            });
    }

    fn toast_overlay(&mut self, ctx: &egui::Context) {        let Some(t) = &self.toast else { return };
        if t.born.elapsed() > Duration::from_secs(5) {
            self.toast = None;
            return;
        }
        let remaining = 5.0 - t.born.elapsed().as_secs_f32();
        let alpha = (remaining / 0.5).clamp(0.0, 1.0);
        let msg = t.message.clone();
        let color = t.color;
        egui::Area::new(egui::Id::new("toast"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(tint(Color32::from_rgb(12, 15, 13), (alpha * 248.0) as u8))
                    .stroke(Stroke::new(1.0, tint(color, (alpha * 160.0) as u8)))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        ui.label(mono(
                            truncate(&msg, 110),
                            9.4,
                            tint(color, (alpha * 255.0) as u8),
                        ));
                    });
            });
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
