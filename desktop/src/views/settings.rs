use super::*;
use crate::app::UpdateStatus;
use crate::config::Config;
use crate::model::{fmt_date_time, Conn};
use crate::theme::{self, AmbientKind, ThemeId};
use crate::update;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Response, Sense,
    Stroke, TextEdit, Ui, Vec2,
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
        ui.add_space(8.0);
        appearance_card(app, ui);
        ui.add_space(10.0);

        let url_trim = app.draft.gateway_url.trim();
        let url_err = if url_trim.is_empty() {
            Some("Required — enter the full URL of your Mem0 gateway.")
        } else if !crate::api::valid_url(url_trim) {
            Some("Use a valid http:// or https:// URL without spaces or query parameters.")
        } else {
            None
        };
        let key_err = if app.draft.api_key.trim().is_empty() {
            Some("Required — use MEM0_SERVER_API_KEY from the VPS gateway.env.")
        } else {
            None
        };
        let base_trim = app.draft.instabox_api_base.trim();
        let base_err = if base_trim.is_empty() || crate::api::valid_url(base_trim) {
            None
        } else {
            Some("Use a valid http:// or https:// URL (blank uses api.instabox.sh).")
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
                            col_faint(),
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
                            if partial_vps { col_gold() } else { col_faint() },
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
                            col_faint(),
                        ));
                    });

                    ui.add_space(10.0);
                    updates_card(app, ui);

                    ui.add_space(10.0);
                    card().show(ui, |ui| {
                        section_head(ui, "E", "KEYBOARD", "SHORTCUTS");
                        ui.add_space(4.0);
                        shortcut_row(ui, "1 ... 6", "Switch view");
                        shortcut_row(ui, "Ctrl+F", "Search memories");
                        shortcut_row(ui, "/", "Find in memories");
                        shortcut_row(ui, "R / F5", "Refresh now");
                        shortcut_row(ui, "Ctrl+V", "Paste in fields");
                        shortcut_row(ui, "Enter", "Save from a field");
                        shortcut_row(ui, "ESC", "Close top inspector");
                        ui.add_space(6.0);
                        hairline(ui);
                        ui.add_space(8.0);
                        ui.label(mono("CONFIG FILE", 7.8, col_faint()));
                        ui.add_space(2.0);
                        ui.label(mono(
                            Config::config_path().display().to_string(),
                            8.2,
                            col_dim(),
                        ));
                    });

                    ui.add_space(10.0);
                    card().show(ui, |ui| {
                        section_head(ui, "F", "APPLY", "COMMIT");
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            if primary_button(ui, "SAVE & RECONNECT").clicked() {
                                submit = true;
                            }
                            if ghost_button(ui, "RELOAD", false).clicked() {
                                app.draft = app.cfg.clone();
                                app.draft_refresh = app.cfg.refresh_secs.to_string();
                                app.accent_input = app.cfg.accent_hex.clone();
                                app.toast_info(
                                    "Draft reloaded",
                                    "The form matches the saved configuration again.",
                                );
                            }
                            let test_label = if app.ping_pending { "TESTING..." } else { "TEST NOW" };
                            if ui
                                .add_enabled(!app.ping_pending, |ui: &mut Ui| {
                                    ghost_button(ui, test_label, app.ping_pending)
                                })
                                .clicked()
                            {
                                app.ping_now();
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
                            if dirty { col_gold() } else { col_faint() },
                        ));
                    });
                },
            );
        });

        if submit {
            app.save_settings();
        }

        ui.add_space(12.0);
        access_keys_card(app, ui);
        ui.add_space(10.0);
        audit_log_card(app, ui);
    });
}

fn access_keys_card(app: &mut App, ui: &mut Ui) {
    let mut reload = false;
    let mut create = false;
    let mut revoke_id: Option<String> = None;
    let mut copy_token: Option<String> = None;
    let mut clear_created = false;

    card().show(ui, |ui| {
        section_head(ui, "G", "ACCESS KEYS", "SCOPED M0K TOKENS");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(mono(
                "Issue least-privilege m0k_ tokens for harnesses (master key required).",
                8.4,
                col_faint(),
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let busy = app.ops.keys_loading;
                if ui
                    .add_enabled(!busy, |ui: &mut Ui| {
                        ghost_button(ui, if busy { "LOADING..." } else { "REFRESH" }, false)
                    })
                    .clicked()
                {
                    reload = true;
                }
            });
        });

        if let Some(created) = app.ops.created_key.clone() {
            ui.add_space(6.0);
            Frame::new()
                .fill(tint(col_mint(), 20))
                .stroke(Stroke::new(1.0, tint(col_mint(), 110)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(mono(
                        format!("NEW KEY '{}'  —  COPY NOW (SHOWN ONCE)", created.name),
                        8.4,
                        col_mint(),
                    ));
                    ui.add_space(3.0);
                    ui.add(egui::Label::new(mono(&created.token, 9.4, col_text())).wrap());
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if primary_button(ui, "COPY TOKEN").clicked() {
                            copy_token = Some(created.token.clone());
                        }
                        if ghost_button(ui, "DISMISS", false).clicked() {
                            clear_created = true;
                        }
                    });
                });
        }

        if let Some(err) = app.ops.keys_error.as_deref() {
            ui.add_space(6.0);
            ui.add(egui::Label::new(mono(format!("Keys: {err}"), 8.4, col_gold())).wrap());
        }

        ui.add_space(8.0);
        hairline(ui);
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            filter_input(ui, "name", "claude-code / opencode", &mut app.ops.key_name, 200.0);
            filter_input(ui, "user", "optional user_id", &mut app.ops.key_user, 150.0);
            filter_input(ui, "app", "optional app_id", &mut app.ops.key_app, 150.0);
            filter_input(ui, "days", "365", &mut app.ops.key_days, 100.0);
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 4.0);
            ui.label(mono("SCOPES", 7.8, col_faint()));
            ui.checkbox(&mut app.ops.key_read, mono("read", 8.4, col_text()));
            ui.checkbox(&mut app.ops.key_write, mono("write", 8.4, col_text()));
            ui.checkbox(&mut app.ops.key_delete, mono("delete", 8.4, col_text()));
            ui.checkbox(&mut app.ops.key_admin, mono("admin", 8.4, col_gold()));
            let busy = app.ops.key_action_rx.is_some();
            if ui
                .add_enabled(!busy && !app.ops.key_name.trim().is_empty(), |ui: &mut Ui| {
                    primary_button(ui, if busy { "WORKING..." } else { "CREATE KEY" })
                })
                .clicked()
            {
                create = true;
            }
        });

        ui.add_space(8.0);
        hairline(ui);
        ui.add_space(6.0);
        if app.ops.keys.is_empty() {
            ui.label(mono("No active scoped keys loaded.", 8.4, col_faint()));
        } else {
            for k in &app.ops.keys {
                inset().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(mono(&k.name, 9.2, col_text()));
                        for s in &k.scopes {
                            chip(ui, s, col_accent(), false);
                        }
                        if let Some(a) = k.app_id.as_deref() {
                            chip(ui, &format!("app:{a}"), col_dim(), false);
                        }
                        if let Some(u) = k.user_id.as_deref() {
                            chip(ui, &format!("user:{u}"), col_dim(), false);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if k.revoked_at.is_some() {
                                chip(ui, "REVOKED", col_red(), false);
                            } else if ghost_button(ui, "REVOKE", false).clicked() {
                                revoke_id = Some(k.id.clone());
                            }
                        });
                    });
                    ui.label(mono(
                        format!(
                            "id={}  ·  created {}  ·  last used {}",
                            truncate(&k.id, 18),
                            fmt_date_time(k.created_at.as_deref()),
                            k.last_used_at
                                .as_deref()
                                .map(|s| fmt_date_time(Some(s)))
                                .unwrap_or_else(|| "never".into())
                        ),
                        7.8,
                        col_faint(),
                    ));
                });
                ui.add_space(4.0);
            }
        }
    });

    if let Some(tok) = copy_token {
        ui.ctx().copy_text(tok);
        app.toast_info("Token copied", "Store this token securely; it cannot be shown again.");
    }
    if clear_created {
        app.ops.created_key = None;
    }
    if reload {
        app.load_keys();
    }
    if create {
        app.create_access_key();
    }
    if let Some(id) = revoke_id {
        app.revoke_access_key(id);
    }
}

fn audit_log_card(app: &mut App, ui: &mut Ui) {
    let mut reload = false;
    card().show(ui, |ui| {
        section_head(
            ui,
            "H",
            "AUDIT LOG",
            &format!("{} TOTAL", app.ops.audit_total),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(mono(
                "Mutations and scoped-key operations recorded by the gateway.",
                8.4,
                col_faint(),
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let busy = app.ops.audit_loading;
                if ui
                    .add_enabled(!busy, |ui: &mut Ui| {
                        ghost_button(ui, if busy { "LOADING..." } else { "REFRESH" }, false)
                    })
                    .clicked()
                {
                    reload = true;
                }
            });
        });
        if let Some(err) = app.ops.audit_error.as_deref() {
            ui.add_space(6.0);
            ui.add(egui::Label::new(mono(format!("Audit: {err}"), 8.4, col_gold())).wrap());
        }
        ui.add_space(6.0);
        if app.ops.audit.is_empty() {
            ui.label(mono("No audit entries loaded.", 8.4, col_faint()));
        } else {
            ScrollArea::vertical()
                .id_salt("audit_log_scroll")
                .max_height(260.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for row in &app.ops.audit {
                        inset().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(mono(fmt_date_time(row.created_at.as_deref()), 7.8, col_faint()));
                                chip(ui, &row.action, col_accent(), false);
                                ui.label(mono(row.actor.as_deref().unwrap_or("master"), 8.0, col_dim()));
                                if let Some(tgt) = row.target.as_deref() {
                                    ui.label(mono(truncate(tgt, 34), 8.0, col_text()));
                                }
                            });
                        });
                        ui.add_space(3.0);
                    }
                });
        }
    });
    if reload {
        app.load_audit();
    }
}

fn appearance_card(app: &mut App, ui: &mut Ui) {
    card().show(ui, |ui| {
        section_head(ui, "UI", "APPEARANCE", "LIVE THEME");
        ui.add_space(8.0);
        let gap = 10.0;
        let avail = ui.available_width();
        let tw = ((avail - gap * 5.0) / 6.0).floor().max(112.0);
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for theme in ThemeId::ALL {
                if theme_tile(ui, theme, app.theme == theme, &app.cfg.accent_hex, tw).clicked() {
                    chosen = Some(theme);
                }
            }
        });
        if let Some(theme) = chosen {
            app.set_theme(theme);
        }
        ui.add_space(8.0);
        let selected = app.theme;
        ui.horizontal_wrapped(|ui| {
            ui.label(mono(selected.label().to_uppercase(), 9.2, col_accent()));
            ui.label(mono(format!("·  {}", selected.blurb()), 9.0, col_dim()));
            if selected.is_transparent() {
                ui.label(mono("·  native desktop blur behind the window", 9.0, col_faint()));
            }
        });
        ui.add_space(8.0);
        hairline(ui);
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            ui.label(mono("ACRYLIC TINT", 8.2, col_faint()));
            let mut picked: Option<&'static str> = None;
            for (name, hex) in theme::ACCENT_PRESETS {
                if accent_swatch(ui, name, hex, app.cfg.accent_hex.eq_ignore_ascii_case(hex)).clicked() {
                    picked = Some(hex);
                }
            }
            if let Some(hex) = picked {
                app.accent_input = hex.to_string();
                app.set_accent(hex);
            }
            ui.add_space(4.0);
            ui.allocate_ui_with_layout(
                Vec2::new(174.0, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(174.0);
                    let err = if theme::parse_hex(&app.accent_input).is_none() {
                        Some("Use a hex colour like #8AB4F8.")
                    } else {
                        None
                    };
                    let resp = field(
                        ui,
                        "Custom hex",
                        "#8AB4F8",
                        &mut app.accent_input,
                        false,
                        err,
                        false,
                    );
                    if resp.changed() {
                        if let Some(c) = theme::parse_hex(&app.accent_input) {
                            let hex = theme::hex_of(c);
                            app.set_accent(&hex);
                        }
                    }
                    if resp.lost_focus() {
                        if let Some(c) = theme::parse_hex(&app.accent_input) {
                            app.accent_input = theme::hex_of(c);
                        } else {
                            app.accent_input = app.cfg.accent_hex.clone();
                        }
                    }
                },
            );
        });
        ui.add_space(6.0);
        let mut motion = app.cfg.ambient_motion;
        if check_row(
            ui,
            "Ambient motion  (sakura petals, embers, drifting stars)",
            &mut motion,
        ) {
            app.set_ambient_motion(motion);
        }
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(mono(
                if selected.ambient() == AmbientKind::None {
                    "This theme is still. Switch to Sakura Blossom, Cafe Ember or Midnight Sapphire for ambient motion."
                } else {
                    "Ambient motion pauses automatically when the window is hidden and repaints at a light 30 fps."
                },
                8.2,
                col_faint(),
            ))
            .wrap(),
        );
    });
}

fn theme_tile(
    ui: &mut Ui,
    theme: ThemeId,
    selected: bool,
    accent_hex: &str,
    width: f32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 98.0), Sense::click());
    let ctx = ui.ctx().clone();
    let hover_t = anim_bool(&ctx, resp.id.with("hover"), resp.hovered(), 0.15);
    let sel_t = anim_bool(&ctx, resp.id.with("selected"), selected, 0.20);
    let p = ui.painter_at(rect);
    let pal = theme.palette(accent_hex);
    let r = rect.translate(Vec2::new(0.0, -1.4 * hover_t));
    let radius = CornerRadius::same(9);

    if hover_t > 0.01 || sel_t > 0.01 {
        let shadow = Color32::from_rgba_unmultiplied(
            0,
            0,
            0,
            (46.0 * (hover_t * 0.7 + sel_t * 0.5)).min(60.0) as u8,
        );
        p.rect_filled(r.translate(Vec2::new(0.0, 2.6)), radius, shadow);
    }
    // Tile body uses the target theme's own palette so every swatch previews
    // its real colours regardless of the active theme.
    p.rect_filled(r, radius, pal.surface);
    let preview = Rect::from_min_max(r.min, Pos2::new(r.right(), r.bottom() - 28.0));
    let top_round = CornerRadius {
        nw: 9,
        ne: 9,
        sw: 0,
        se: 0,
    };
    let preview_bg = if theme == ThemeId::Acrylic {
        Color32::from_rgb(16, 22, 34)
    } else {
        pal.ink
    };
    p.rect_filled(preview, top_round, preview_bg);

    let pi = preview.shrink2(Vec2::new(2.0, 2.0));
    let pp = p.with_clip_rect(pi);
    let pw = pi.width();
    let ph = pi.height();
    if theme == ThemeId::Acrylic {
        let cell = 6.0;
        let cols = (pw / cell).ceil() as i32 + 1;
        let rows = (ph / cell).ceil() as i32 + 1;
        for row in 0..rows {
            for col in 0..cols {
                if (row + col) % 2 == 0 {
                    let cr = Rect::from_min_size(
                        Pos2::new(pi.left() + col as f32 * cell, pi.top() + row as f32 * cell),
                        Vec2::splat(cell),
                    );
                    pp.rect_filled(
                        cr,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                    );
                }
            }
        }
    }
    // Left navigation rail.
    let rail_w = (pw * 0.14).max(9.0);
    let rail_fill = if theme == ThemeId::Acrylic {
        Color32::from_rgba_unmultiplied(pal.ink.r(), pal.ink.g(), pal.ink.b(), 170)
    } else {
        pal.ink
    };
    pp.rect_filled(
        Rect::from_min_size(pi.min, Vec2::new(rail_w, ph)),
        CornerRadius::ZERO,
        rail_fill,
    );
    pp.vline(
        pi.left() + rail_w,
        pi.y_range(),
        Stroke::new(1.0, pal.rule_soft),
    );
    pp.circle_filled(
        Pos2::new(pi.left() + rail_w * 0.5, pi.top() + 10.0),
        2.4,
        pal.lime,
    );
    // Header strip.
    let header_h = 13.0;
    let header = Rect::from_min_size(
        Pos2::new(pi.left() + rail_w, pi.top()),
        Vec2::new(pw - rail_w, header_h),
    );
    let header_fill = if theme == ThemeId::Acrylic {
        Color32::from_rgba_unmultiplied(pal.surface.r(), pal.surface.g(), pal.surface.b(), 180)
    } else {
        pal.surface
    };
    pp.rect_filled(header, CornerRadius::ZERO, header_fill);
    pp.hline(
        header.x_range(),
        header.bottom(),
        Stroke::new(1.0, pal.rule_soft),
    );
    pp.rect_filled(
        Rect::from_min_size(
            Pos2::new(header.left() + 6.0, header.center().y - 1.5),
            Vec2::new(pw * 0.22, 3.0),
        ),
        CornerRadius::same(1),
        pal.text,
    );
    // Main mini card.
    let card_rect = Rect::from_min_size(
        Pos2::new(pi.left() + rail_w + 7.0, pi.top() + 19.0),
        Vec2::new((pw - rail_w - 14.0).max(24.0), (ph - 23.0).max(14.0)),
    );
    let card_fill = if theme == ThemeId::Acrylic {
        Color32::from_rgba_unmultiplied(pal.card.r(), pal.card.g(), pal.card.b(), 215)
    } else {
        pal.card
    };
    pp.rect_filled(card_rect, CornerRadius::same(4), card_fill);
    pp.rect_stroke(
        card_rect,
        CornerRadius::same(4),
        Stroke::new(1.0, pal.rule_soft),
        egui::StrokeKind::Inside,
    );
    let lx = card_rect.left() + 6.0;
    pp.rect_filled(
        Rect::from_min_size(
            Pos2::new(lx, card_rect.top() + 6.0),
            Vec2::new(card_rect.width() * 0.42, 2.6),
        ),
        CornerRadius::same(1),
        pal.dim,
    );
    pp.rect_filled(
        Rect::from_min_size(
            Pos2::new(lx, card_rect.top() + 12.0),
            Vec2::new(card_rect.width() * 0.58, 2.0),
        ),
        CornerRadius::same(1),
        pal.faint,
    );
    pp.rect_filled(
        Rect::from_min_size(
            Pos2::new(lx, card_rect.top() + 18.0),
            Vec2::new(card_rect.width() * 0.24, 3.4),
        ),
        CornerRadius::same(2),
        pal.lime,
    );

    // Theme-specific ornament in the upper-right of the preview.
    let orn = Pos2::new(pi.right() - 22.0, pi.top() + 28.0);
    match theme {
        ThemeId::Sakura => {
            let petal = Color32::from_rgb(248, 152, 188);
            let petal_light = Color32::from_rgb(255, 206, 224);
            mini_petal(&pp, orn + Vec2::new(0.0, -4.0), -0.6, 5.2, petal);
            mini_petal(&pp, orn + Vec2::new(-8.0, 4.0), -1.9, 4.4, petal_light);
            mini_petal(&pp, orn + Vec2::new(7.0, 6.0), 0.7, 4.0, petal);
            mini_petal(&pp, orn + Vec2::new(-1.0, 12.0), 2.4, 3.4, petal_light);
            pp.circle_filled(
                orn + Vec2::new(1.0, 5.0),
                1.2,
                Color32::from_rgb(255, 232, 240),
            );
        }
        ThemeId::Aurora => {
            let c = Pos2::new(pi.right() - 20.0, pi.top() + 24.0);
            let pts = vec![
                c + Vec2::new(0.0, -11.0),
                c + Vec2::new(8.0, 0.0),
                c + Vec2::new(0.0, 11.0),
                c + Vec2::new(-8.0, 0.0),
            ];
            let inner = vec![
                c + Vec2::new(0.0, -6.5),
                c + Vec2::new(4.6, 0.0),
                c + Vec2::new(0.0, 6.5),
                c + Vec2::new(-4.6, 0.0),
            ];
            pp.add(egui::Shape::convex_polygon(
                pts,
                Color32::from_rgba_unmultiplied(pal.lime.r(), pal.lime.g(), pal.lime.b(), 34),
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(pal.lime.r(), pal.lime.g(), pal.lime.b(), 150),
                ),
            ));
            pp.add(egui::Shape::convex_polygon(inner, pal.lime, Stroke::NONE));
            pp.circle_filled(
                c + Vec2::new(-1.8, -1.8),
                1.1,
                Color32::from_rgb(230, 240, 255),
            );
        }
        ThemeId::Amoled => {
            let c = Pos2::new(pi.right() - 20.0, pi.top() + 24.0);
            pp.circle_stroke(
                c,
                11.0,
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(pal.lime.r(), pal.lime.g(), pal.lime.b(), 90),
                ),
            );
            pp.circle_stroke(c, 6.5, Stroke::new(1.4, pal.lime));
            pp.circle_filled(c, 2.0, pal.lime);
        }
        ThemeId::Ember => {
            let c = Pos2::new(pi.right() - 20.0, pi.top() + 24.0);
            for (rad, a) in [(18.0, 16u8), (11.0, 30), (5.0, 120)] {
                pp.circle_filled(
                    c,
                    rad,
                    Color32::from_rgba_unmultiplied(pal.lime.r(), pal.lime.g(), pal.lime.b(), a),
                );
            }
            pp.circle_filled(c + Vec2::new(7.0, 9.0), 1.3, pal.lime);
            pp.circle_filled(c + Vec2::new(-6.0, 13.0), 0.9, pal.gold);
        }
        ThemeId::Graphite => {
            let c = Pos2::new(pi.right() - 20.0, pi.top() + 24.0);
            pp.circle_stroke(
                c,
                10.0,
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(pal.lime.r(), pal.lime.g(), pal.lime.b(), 80),
                ),
            );
            pp.circle_filled(c + Vec2::new(-3.0, 0.0), 1.4, pal.lime);
            pp.circle_filled(c, 1.8, pal.lime);
            pp.circle_filled(c + Vec2::new(3.0, 0.0), 1.4, pal.lime);
        }
        ThemeId::Acrylic => {
            for dx in [0.0f32, 16.0] {
                let pts = vec![
                    Pos2::new(pi.right() - 46.0 + dx, pi.top() + 2.0),
                    Pos2::new(pi.right() - 30.0 + dx, pi.top() + 2.0),
                    Pos2::new(pi.right() - 62.0 + dx, pi.bottom()),
                    Pos2::new(pi.right() - 78.0 + dx, pi.bottom()),
                ];
                pp.add(egui::Shape::convex_polygon(
                    pts,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 15),
                    Stroke::NONE,
                ));
            }
        }
    }

    // Label row.
    let label_y = rect.bottom() - 14.0;
    let label_room = (r.width() - 32.0).max(40.0);
    p.text(
        Pos2::new(r.left() + 10.0, label_y),
        Align2::LEFT_CENTER,
        truncate(theme.label(), fit_chars(label_room, 10.0)),
        disp(10.0, pal.text),
        pal.text,
    );
    // Accent underline dot.
    p.circle_filled(Pos2::new(r.right() - 12.0, label_y), 2.6, pal.lime);

    // Selection check badge.
    if sel_t > 0.01 {
        let c = Pos2::new(r.right() - 13.0, r.top() + 13.0);
        p.circle_filled(c, 8.0, palette_alpha(pal.lime, sel_t));
        let a = palette_alpha(pal.on_accent, sel_t);
        p.line_segment(
            [c + Vec2::new(-3.4, 0.2), c + Vec2::new(-0.8, 2.8)],
            Stroke::new(1.6, a),
        );
        p.line_segment(
            [c + Vec2::new(-0.8, 2.8), c + Vec2::new(3.6, -2.4)],
            Stroke::new(1.6, a),
        );
    }

    let edge_t = hover_t.max(sel_t);
    let stroke_col = theme::lerp_color(pal.rule, pal.lime, edge_t);
    p.rect_stroke(
        r,
        radius,
        Stroke::new(1.0 + 0.8 * sel_t, stroke_col),
        egui::StrokeKind::Inside,
    );
    if sel_t > 0.01 {
        p.rect_stroke(
            r.expand(1.5),
            CornerRadius::same(10),
            Stroke::new(1.0, palette_alpha(pal.lime, sel_t * 0.28)),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

fn palette_alpha(color: Color32, t: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (color.a() as f32 * t.clamp(0.0, 1.0)) as u8,
    )
}

fn mini_petal(p: &egui::Painter, center: Pos2, angle: f32, len: f32, color: Color32) {
    let norm = [
        (-0.9f32, 0.0f32),
        (-0.3, 0.55),
        (0.35, 0.5),
        (0.95, 0.0),
        (0.35, -0.5),
        (-0.3, -0.55),
    ];
    let (sin, cos) = angle.sin_cos();
    let pts: Vec<Pos2> = norm
        .iter()
        .map(|&(a, b)| {
            let lx = a * len;
            let ly = b * len * 0.62;
            Pos2::new(
                center.x + lx * cos - ly * sin,
                center.y + lx * sin + ly * cos,
            )
        })
        .collect();
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

fn accent_swatch(ui: &mut Ui, name: &str, hex: &str, selected: bool) -> Response {
    let color = theme::parse_hex(hex).unwrap_or(Color32::from_gray(140));
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(25.0), Sense::click());
    let ctx = ui.ctx().clone();
    let hover = anim_bool(&ctx, resp.id.with("hover"), resp.hovered(), 0.12);
    let sel = anim_bool(&ctx, resp.id.with("sel"), selected, 0.16);
    let p = ui.painter_at(rect);
    let c = rect.center();
    if sel > 0.01 {
        p.circle_stroke(c, 11.0, Stroke::new(1.4, palette_alpha(color, sel)));
    } else if hover > 0.01 {
        p.circle_stroke(
            c,
            11.0,
            Stroke::new(1.0, palette_alpha(color, hover * 0.55)),
        );
    }
    p.circle_filled(c, 8.4 + hover * 0.6, color);
    p.circle_stroke(
        c,
        8.4 + hover * 0.6,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 48)),
    );
    resp.on_hover_text(format!("{name}  {hex}"))
}

fn updates_card(app: &mut App, ui: &mut Ui) {
    card().show(ui, |ui| {
        section_head(ui, "D", "UPDATES", "GITHUB RELEASES");
        ui.add_space(6.0);
        ui.label(mono(
            format!("MEM0 MONITOR  v{}", update::current_version()),
            10.2,
            col_text(),
        ));
        ui.add_space(3.0);
        let (status_text, status_color) = match &app.update_status {
            UpdateStatus::Idle => ("Not checked yet".to_string(), col_faint()),
            UpdateStatus::Checking => ("Checking GitHub Releases...".to_string(), col_dim()),
            UpdateStatus::UpToDate { latest } => (
                format!("Up to date  ·  latest release v{latest}"),
                col_mint(),
            ),
            UpdateStatus::Available(info) => (
                format!(
                    "Update available  ·  v{}  (you have v{})",
                    info.version,
                    update::current_version()
                ),
                col_accent(),
            ),
            UpdateStatus::Failed(err) => (format!("Check failed: {err}"), col_gold()),
        };
        ui.add(egui::Label::new(mono(status_text, 9.0, status_color)).wrap());
        ui.add_space(8.0);
        let checking = matches!(app.update_status, UpdateStatus::Checking);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if ghost_button(ui, if checking { "CHECKING..." } else { "CHECK FOR UPDATES" }, false)
                .clicked()
                && !checking
            {
                app.check_updates(true);
            }
            if let Some(info) = app.update_available().cloned() {
                if ghost_button(ui, "VIEW UPDATE", true).clicked() {
                    app.open_update_popup();
                }
                if ghost_button(ui, "RELEASE PAGE", false).clicked()
                    && update::is_web_url(&info.html_url)
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(info.html_url.clone()));
                }
            }
        });
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(mono(
                "A silent check runs once at launch. When a newer release exists, a native popup opens inside the app with the release notes and download buttons.",
                8.2,
                col_faint(),
            ))
            .wrap(),
        );
    });
}

fn connection_banner(app: &App, ui: &mut Ui) {
    let url = app.draft.gateway_url.trim();
    let key_empty = app.draft.api_key.trim().is_empty();
    let conn = app.snap.conn.unwrap_or(Conn::Unknown);
    let hint: Option<(Color32, &str, String)> = if url.is_empty() {
        Some((
            col_gold(),
            "SETUP REQUIRED",
            if key_empty {
                "Enter your Mem0 gateway URL and API key, then press Save & Reconnect.".to_string()
            } else {
                "Enter your Mem0 gateway URL, then press Save & Reconnect.".to_string()
            },
        ))
    } else if !crate::api::valid_url(url) {
        Some((
            col_gold(),
            "CHECK GATEWAY URL",
            "Use a valid http:// or https:// URL without spaces or query parameters.".to_string(),
        ))
    } else if key_empty {
        Some((
            col_gold(),
            "API KEY REQUIRED",
            "Add MEM0_SERVER_API_KEY from the VPS gateway.env to authenticate /v1 requests."
                .to_string(),
        ))
    } else {
        match conn {
            Conn::AuthError => Some((
                col_gold(),
                "AUTHENTICATION FAILED",
                "The gateway rejected the API key. Check MEM0_SERVER_API_KEY and save again."
                    .to_string(),
            )),
            Conn::Offline => Some((
                col_red(),
                "GATEWAY UNREACHABLE",
                app.snap
                    .errors
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Could not reach the gateway from this machine.".into()),
            )),
            _ if !app.snap.errors.is_empty() => {
                Some((col_gold(), "PARTIAL SYNC", app.snap.errors.join("  •  ")))
            }
            _ => None,
        }
    };
    let Some((color, title, body)) = hint else {
        return;
    };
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
                    ui.add(egui::Label::new(mono(body, 9.4, col_text())).wrap());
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
    ui.label(mono(label.to_uppercase(), 8.0, col_dim()));
    ui.add_space(2.0);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(4), col_ink());
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, col_rule()),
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
                    .color(col_faint()),
            )
            .font(mono_id(10.8))
            .text_color(col_text())
            .password(password)
            .frame(Frame::NONE)
            .desired_width(inner.width()),
    );
    if focus {
        resp.request_focus();
    }
    let border = if error.is_some() {
        col_gold()
    } else if resp.has_focus() {
        col_accent_dim()
    } else {
        col_rule()
    };
    ui.painter_at(rect).rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    if let Some(err) = error {
        ui.add_space(3.0);
        ui.add(egui::Label::new(mono(err, 8.2, col_gold())).wrap());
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
        col_dim(),
    );
    let track = Rect::from_min_size(
        Pos2::new(rect.right() - 28.0, rect.center().y - 7.0),
        Vec2::new(28.0, 14.0),
    );
    if *value {
        p.rect_filled(track, CornerRadius::same(7), tint(col_accent(), 56));
        p.rect_stroke(
            track,
            CornerRadius::same(7),
            Stroke::new(1.0, col_accent_dim()),
            egui::StrokeKind::Inside,
        );
    } else {
        p.rect_filled(track, CornerRadius::same(7), col_card());
        p.rect_stroke(
            track,
            CornerRadius::same(7),
            Stroke::new(1.0, col_rule()),
            egui::StrokeKind::Inside,
        );
    }
    let knob_x = if *value {
        track.right() - 8.0
    } else {
        track.left() + 8.0
    };
    p.circle_filled(
        Pos2::new(knob_x, track.center().y),
        4.2,
        if *value { col_accent() } else { col_dim() },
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
    let galley = p.layout_no_wrap(key.to_string(), mono_id(8.2), col_text());
    let kw = (galley.size().x + 12.0).max(26.0);
    let kr = Rect::from_min_size(
        Pos2::new(rect.left(), rect.center().y - 9.0),
        Vec2::new(kw, 18.0),
    );
    p.rect_filled(kr, CornerRadius::same(3), col_ink());
    p.rect_stroke(
        kr,
        CornerRadius::same(3),
        Stroke::new(1.0, col_rule()),
        egui::StrokeKind::Inside,
    );
    p.galley(kr.center() - galley.size() / 2.0, galley, col_text());
    p.text(
        Pos2::new(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        label,
        mono_id(8.6),
        col_dim(),
    );
}
