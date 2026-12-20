use super::*;
use crate::config::Config;
use crate::model::Conn;
use eframe::egui::{
    self, Align, Align2, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Response, Sense, Stroke,
    TextEdit, Ui, Vec2,
};

pub fn settings(app: &mut App, ui: &mut Ui) {
    let focus_gateway = app.focus_gateway;
    app.focus_gateway = false;

    let status_right = match app.snap.conn.unwrap_or(Conn::Unknown) {
        Conn::Online => format!("CONNECTED  /  {} MS", app.snap.latency_ms),
        Conn::AuthError => "AUTH ERROR".to_string(),
        Conn::Offline => "OFFLINE".to_string(),
        Conn::Unknown => "NOT TESTED".to_string(),
    };

    page(ui, "settings_scroll", |ui| {
        masthead(
            ui,
            "CONTROL  /  SETTINGS",
            "Connection & tuning",
            &status_right,
        );

        connection_banner(app, ui);
        ui.add_space(6.0);

        let url_trim = app.draft.gateway_url.trim();
        let url_err = if url_trim.is_empty() {
            Some("Required — enter the full URL of your Mem0 gateway.")
        } else if !(url_trim.starts_with("https://") || url_trim.starts_with("http://")) {
            Some("Must start with https:// or http://.")
        } else {
            None
        };
        let key_err = if app.draft.api_key.trim().is_empty() {
            Some("Required — use MEM0_SERVER_API_KEY from the VPS gateway.env.")
        } else {
            None
        };
        let base_trim = app.draft.instabox_api_base.trim();
        let base_err = if base_trim.is_empty()
            || base_trim.starts_with("https://")
            || base_trim.starts_with("http://")
        {
            None
        } else {
            Some("Must start with https:// or http:// (blank uses api.instabox.sh).")
        };
        let refresh_trim = app.draft_refresh.trim();
        let refresh_err = match refresh_trim.parse::<u64>() {
            Ok(secs) if (5..=3600).contains(&secs) => None,
            _ => Some("Whole number between 5 and 3600 seconds."),
        };
        let partial_vps = app.draft.instabox_api_key.trim().is_empty()
            != app.draft.instabox_machine_id.trim().is_empty();

        let total = ui.available_width();
        let left_w = ((total - 12.0) * 0.58).floor();
        let right_w = total - 12.0 - left_w;
        let mut submit = false;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(left_w);
                    card().show(ui, |ui| {
                        section_head(ui, "A", "MEM0 GATEWAY", "REQUIRED");
                        ui.add_space(4.0);
                        let r = field(
                            ui,
                            "Gateway URL",
                            "https://your-gateway.example.com",
                            &mut app.draft.gateway_url,
                            false,
                            url_err,
                            focus_gateway,
                        );
                        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(6.0);
                        let r = field(
                            ui,
                            "Gateway API key",
                            "Bearer token for /v1/* endpoints",
                            &mut app.draft.api_key,
                            !app.show_secret,
                            key_err,
                            false,
                        );
                        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(4.0);
                        let mut show = app.show_secret;
                        if check_row(ui, "Reveal API keys", &mut show) {
                            app.show_secret = show;
                        }
                        ui.add_space(6.0);
                        ui.label(mono(
                            "The gateway must expose /health, /v1/stats, /v1/memories, /v1/requests and /v1/entities.",
                            8.4,
                            FAINT,
                        ));
                    });

                    ui.add_space(10.0);
                    card().show(ui, |ui| {
                        section_head(ui, "B", "VPS TELEMETRY", "OPTIONAL");
                        ui.add_space(4.0);
                        let r = field(
                            ui,
                            "InstaBox API key",
                            "X-API-Key for api.instabox.sh",
                            &mut app.draft.instabox_api_key,
                            !app.show_secret,
                            None,
                            false,
                        );
                        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(6.0);
                        let r = field(
                            ui,
                            "Machine ID",
                            "m_xxxxxxxxxxxxxxxx",
                            &mut app.draft.instabox_machine_id,
                            false,
                            None,
                            false,
                        );
                        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(6.0);
                        let r = field(
                            ui,
                            "API base",
                            "https://api.instabox.sh",
                            &mut app.draft.instabox_api_base,
                            false,
                            base_err,
                            false,
                        );
                        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(6.0);
                        ui.label(mono(
                            if partial_vps {
                                "VPS telemetry needs both the InstaBox API key and Machine ID."
                            } else {
                                "Leave both fields blank to hide VPS telemetry. The key is only sent to the API base above."
                            },
                            8.4,
                            if partial_vps { GOLD } else { FAINT },
                        ));
                    });
                },
            );

            ui.allocate_ui_with_layout(
                Vec2::new(right_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(right_w);
                    card().show(ui, |ui| {
                        section_head(ui, "C", "REFRESH LOOP", "RUNTIME");
                        ui.add_space(6.0);
                        let mut auto = app.draft.auto_refresh;
                        if check_row(ui, "Auto refresh snapshot", &mut auto) {
                            app.draft.auto_refresh = auto;
                        }
                        ui.add_space(8.0);
                        let r = field(
                            ui,
                            "Interval  /  seconds",
                            "30",
                            &mut app.draft_refresh,
                            false,
                            refresh_err,
                            false,
                        );
                        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for secs in [10u64, 30, 60, 120] {
                                if ghost_button(
                                    ui,
                                    &format!("{secs}S"),
                                    app.draft_refresh == secs.to_string(),
                                )
                                .clicked()
                                {
                                    app.draft_refresh = secs.to_string();
                                }
                            }
                        });
                        ui.add_space(8.0);
                        hairline(ui);
                        ui.add_space(8.0);
                        ui.label(mono(
                            "AUTO REFRESH RUNS WHILE THE WINDOW IS OPEN. MANUAL REFRESH IS ALWAYS AVAILABLE WITH R OR THE HEADER RING.",
                            7.6,
                            FAINT,
                        ));
                    });

                    ui.add_space(10.0);
                    card().show(ui, |ui| {
                        section_head(ui, "D", "KEYBOARD", "SHORTCUTS");
                        ui.add_space(4.0);
                        shortcut_row(ui, "1 ... 5", "Switch view");
                        shortcut_row(ui, "/", "Find in memories");
                        shortcut_row(ui, "R", "Refresh now");
                        shortcut_row(ui, "Ctrl+V", "Paste in fields");
                        shortcut_row(ui, "Enter", "Save from a field");
                        shortcut_row(ui, "ESC", "Close inspector");
                        ui.add_space(6.0);
                        hairline(ui);
                        ui.add_space(8.0);
                        ui.label(mono("CONFIG FILE", 7.8, FAINT));
                        ui.add_space(2.0);
                        ui.label(mono(
                            Config::config_path().display().to_string(),
                            8.2,
                            DIM,
                        ));
                    });

                    ui.add_space(10.0);
                    card().show(ui, |ui| {
                        section_head(ui, "E", "APPLY", "COMMIT");
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if primary_button(ui, "SAVE & RECONNECT").clicked() {
                                submit = true;
                            }
                            if ghost_button(ui, "RELOAD", false).clicked() {
                                app.draft = app.cfg.clone();
                                app.draft_refresh = app.cfg.refresh_secs.to_string();
                                app.toast_info(
                                    "Draft reloaded",
                                    "The form matches the saved configuration again.",
                                );
                            }
                            if ghost_button(ui, "TEST NOW", false).clicked() {
                                if app.loading {
                                    app.toast_info(
                                        "Refresh already running",
                                        "Give the current request a moment to finish.",
                                    );
                                } else {
                                    app.refresh();
                                    app.toast_info(
                                        "Refreshing now",
                                        "Pulling a fresh snapshot from the gateway.",
                                    );
                                }
                            }
                        });
                        let dirty = is_dirty(app);
                        ui.add_space(4.0);
                        ui.label(mono(
                            if dirty {
                                "UNSAVED CHANGES  /  SAVE TO APPLY"
                            } else {
                                "IN SYNC WITH ACTIVE CONFIG"
                            },
                            7.8,
                            if dirty { GOLD } else { FAINT },
                        ));
                    });
                },
            );
        });

        if submit {
            app.save_settings();
        }
    });
}

fn connection_banner(app: &App, ui: &mut Ui) {
    let url = app.draft.gateway_url.trim();
    let key_empty = app.draft.api_key.trim().is_empty();
    let conn = app.snap.conn.unwrap_or(Conn::Unknown);
    let hint: Option<(Color32, &str, String)> = if url.is_empty() {
        Some((
            GOLD,
            "SETUP REQUIRED",
            if key_empty {
                "Enter your Mem0 gateway URL and API key, then press Save & Reconnect.".to_string()
            } else {
                "Enter your Mem0 gateway URL, then press Save & Reconnect.".to_string()
            },
        ))
    } else if !(url.starts_with("https://") || url.starts_with("http://")) {
        Some((
            GOLD,
            "CHECK GATEWAY URL",
            "The gateway URL must start with https:// or http://.".to_string(),
        ))
    } else if key_empty {
        Some((
            GOLD,
            "API KEY REQUIRED",
            "Add MEM0_SERVER_API_KEY from the VPS gateway.env to authenticate /v1 requests."
                .to_string(),
        ))
    } else {
        match conn {
            Conn::AuthError => Some((
                GOLD,
                "AUTHENTICATION FAILED",
                "The gateway rejected the API key. Check MEM0_SERVER_API_KEY and save again."
                    .to_string(),
            )),
            Conn::Offline => Some((
                RED,
                "GATEWAY UNREACHABLE",
                app.snap
                    .errors
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Could not reach the gateway from this machine.".into()),
            )),
            _ if !app.snap.errors.is_empty() => {
                Some((GOLD, "PARTIAL SYNC", app.snap.errors.join("  •  ")))
            }
            _ => None,
        }
    };
    let Some((color, title, body)) = hint else { return };
    Frame::new()
        .fill(tint(color, 18))
        .stroke(Stroke::new(1.0, tint(color, 95)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::hover());
                let p = ui.painter_at(dot);
                p.circle_filled(dot.center(), 5.0, color);
                p.circle_stroke(dot.center(), 8.0, Stroke::new(1.0, tint(color, 80)));
                let text_w = (ui.available_width() - 26.0).max(120.0);
                ui.vertical(|ui| {
                    ui.set_width(text_w);
                    ui.label(mono(title, 8.2, color));
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(mono(body, 9.4, TEXT))
                            .wrap(),
                    );
                });
            });
        });
}

fn is_dirty(app: &App) -> bool {
    app.draft.gateway_url != app.cfg.gateway_url
        || app.draft.api_key != app.cfg.api_key
        || app.draft.instabox_api_key != app.cfg.instabox_api_key
        || app.draft.instabox_machine_id != app.cfg.instabox_machine_id
        || app.draft.instabox_api_base != app.cfg.instabox_api_base
        || app.draft.auto_refresh != app.cfg.auto_refresh
        || app.draft_refresh != app.cfg.refresh_secs.to_string()
}

#[allow(clippy::too_many_arguments)]
fn field(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    value: &mut String,
    password: bool,
    error: Option<&str>,
    focus: bool,
) -> Response {
    ui.label(mono(label.to_uppercase(), 8.0, DIM));
    ui.add_space(2.0);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(4), INK);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, RULE),
        egui::StrokeKind::Inside,
    );
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + 9.0, rect.top() + 7.0),
        Pos2::new(rect.right() - 9.0, rect.bottom() - 7.0),
    );
    let resp = ui.put(
        inner,
        TextEdit::singleline(value)
            .hint_text(
                egui::RichText::new(hint)
                    .font(mono_id(9.4))
                    .color(FAINT),
            )
            .font(mono_id(10.8))
            .text_color(TEXT)
            .password(password)
            .frame(Frame::NONE)
            .desired_width(inner.width()),
    );
    if focus {
        resp.request_focus();
    }
    let border = if error.is_some() {
        GOLD
    } else if resp.has_focus() {
        LIME_DIM
    } else {
        RULE
    };
    ui.painter_at(rect).rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    if let Some(err) = error {
        ui.add_space(3.0);
        ui.add(egui::Label::new(mono(err, 8.2, GOLD)).wrap());
    }
    resp
}

fn check_row(ui: &mut Ui, label: &str, value: &mut bool) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click());
    let p = ui.painter_at(rect);
    p.text(
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        mono_id(9.0),
        DIM,
    );
    let track = Rect::from_min_size(
        Pos2::new(rect.right() - 28.0, rect.center().y - 7.0),
        Vec2::new(28.0, 14.0),
    );
    if *value {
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
    let knob_x = if *value { track.right() - 8.0 } else { track.left() + 8.0 };
    p.circle_filled(
        Pos2::new(knob_x, track.center().y),
        4.2,
        if *value { LIME } else { DIM },
    );
    if resp.clicked() {
        *value = !*value;
        true
    } else {
        false
    }
}

fn shortcut_row(ui: &mut Ui, key: &str, label: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::hover());
    let p = ui.painter_at(rect);
    let galley = p.layout_no_wrap(key.to_string(), mono_id(8.2), TEXT);
    let kw = (galley.size().x + 12.0).max(26.0);
    let kr = Rect::from_min_size(
        Pos2::new(rect.left(), rect.center().y - 9.0),
        Vec2::new(kw, 18.0),
    );
    p.rect_filled(kr, CornerRadius::same(3), INK);
    p.rect_stroke(
        kr,
        CornerRadius::same(3),
        Stroke::new(1.0, RULE),
        egui::StrokeKind::Inside,
    );
    p.galley(kr.center() - galley.size() / 2.0, galley, TEXT);
    p.text(
        Pos2::new(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        label,
        mono_id(8.6),
        DIM,
    );
}
