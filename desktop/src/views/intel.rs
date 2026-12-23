//! Gateway intelligence extensions: profile, context, review queue, relations,
//! and documents. Read-only except review approve/decline.
use super::{card, chip, filter_input, ghost_button, hairline, kv_row, masthead, page, section_head};
use crate::app::App;
use crate::theme::*;
use crate::widgets::kind_color;
use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, ScrollArea, Stroke, Ui, Vec2};

const TOP_CARD_MIN_H: f32 = 240.0;
const BOTTOM_CARD_MIN_H: f32 = 210.0;

pub fn intel(app: &mut App, ui: &mut Ui) {
    let mut request_reload = false;

    page(ui, "intel_scroll", |ui| {
        let updated = app
            .intel
            .fetched_at
            .as_ref()
            .map(|t| format!("UPDATED {}", t.format("%H:%M:%S")))
            .unwrap_or_else(|| "NOT LOADED".to_string());
        masthead(
            ui,
            "INTELLIGENCE  /  GATEWAY EXTENSIONS",
            "Memory intelligence",
            &updated,
        );

        ui.horizontal(|ui| {
            let status = if app.intel_loading {
                "SYNCING PROFILE, CONTEXT, DOCS & QUEUE..."
            } else {
                "PROFILE  /  CONTEXT  /  REVIEW  /  RELATIONS  /  DOCUMENTS"
            };
            ui.label(mono(status, 8.0, col_faint()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if app.intel_loading {
                    "LOADING..."
                } else {
                    "REFRESH"
                };
                if ghost_button(ui, label, app.intel_loading).clicked() && !app.intel_loading {
                    request_reload = true;
                }
            });
        });

        if app.intel_loading && app.intel.is_empty() {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(6.0);
                ui.label(mono(
                    "Loading profile, context, documents and review queue...",
                    9.4,
                    col_dim(),
                ));
                ui.add_space(6.0);
            });
            return;
        }

        if !app.intel.errors.is_empty() {
            let joined = app.intel.errors.join("   /   ");
            Frame::new()
                .fill(tint(col_red(), 18))
                .stroke(Stroke::new(1.0, tint(col_red(), 90)))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(mono(truncate(&joined, 260), 8.4, col_red())).wrap());
                });
        }

        ui.columns(2, |cols| {
            profile_card(app, &mut cols[0]);
            context_card(app, &mut cols[1]);
        });
        dreaming_card(app, ui);
        core_memory_card(app, ui);
        reflect_card(app, ui);
        review_card(app, ui);
        ui.columns(2, |cols| {
            relations_card(app, &mut cols[0]);
            documents_card(app, &mut cols[1]);
        });
    });

    if request_reload {
        app.load_intel();
    }
}

fn empty_hint(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.add(egui::Label::new(mono(text, 8.8, col_dim())).wrap());
}

fn item_box(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(col_ink())
        .stroke(Stroke::new(1.0, col_rule_soft()))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    ui.add_space(4.0);
}

fn profile_card(app: &App, ui: &mut Ui) {
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(TOP_CARD_MIN_H);
        let considered = app
            .intel
            .profile
            .as_ref()
            .map(|p| p.profile.stats.considered)
            .unwrap_or(0);
        section_head(ui, "01", "PROFILE", &format!("{considered} CONSIDERED"));
        let Some(resp) = &app.intel.profile else {
            empty_hint(ui, "No profile returned. Add memories or check the gateway.");
            return;
        };
        let profile = &resp.profile;
        if !profile.summary.trim().is_empty() {
            ui.add_space(2.0);
            ui.add(egui::Label::new(body(truncate(&profile.summary, 220), 11.4, col_text())).wrap());
            ui.add_space(4.0);
        }
        kv_row(ui, "Static facts", &profile.stats.static_count.to_string());
        kv_row(ui, "Dynamic facts", &profile.stats.dynamic.to_string());
        if !profile.buckets.is_empty() {
            let summary = profile
                .buckets
                .iter()
                .map(|(name, items)| format!("{name} {}", items.len()))
                .collect::<Vec<_>>()
                .join("  /  ");
            ui.add_space(2.0);
            ui.add(egui::Label::new(mono(truncate(&summary, 120), 8.0, col_faint())).wrap());
        }
        ui.add_space(6.0);
        hairline(ui);
        ui.add_space(6.0);
        let has_items = !profile.static_items.is_empty() || !profile.dynamic.is_empty();
        if !has_items {
            empty_hint(ui, "No extracted profile facts yet.");
            return;
        }
        ScrollArea::vertical()
            .id_salt("intel_profile_items")
            .auto_shrink([false, true])
            .max_height(180.0)
            .show(ui, |ui| {
                for item in profile
                    .static_items
                    .iter()
                    .take(4)
                    .chain(profile.dynamic.iter().take(4))
                {
                    let kind = item.kind.as_deref().unwrap_or("record");
                    item_box(ui, |ui| {
                        chip(ui, kind, kind_color(kind), false);
                        ui.add_space(3.0);
                        ui.add(
                            egui::Label::new(body(truncate(&item.memory, 150), 11.0, col_text()))
                                .wrap(),
                        )
                        .on_hover_text(&item.memory);
                    });
                }
            });
    });
}

fn context_card(app: &mut App, ui: &mut Ui) {
    let mut save_org = false;
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(TOP_CARD_MIN_H);
        let scopes = app
            .intel
            .context
            .as_ref()
            .map(|c| c.scopes.len())
            .unwrap_or(0);
        let max_chars = app
            .intel
            .context
            .as_ref()
            .map(|c| c.max_chars)
            .unwrap_or(1500);
        section_head(ui, "02", "CONTEXT", &format!("{scopes} SCOPES"));
        kv_row(ui, "Max chars", &max_chars.to_string());
        ui.add_space(4.0);
        ui.label(mono("ORG MEMORY POLICY", 7.8, col_accent_dim()));
        ui.add_space(2.0);
        let resp = ui.add(
            egui::TextEdit::multiline(&mut app.org_context_draft)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text(
                    egui::RichText::new("Global extraction rules injected into memory writes...")
                        .font(mono_id(9.2))
                        .color(col_faint()),
                )
                .font(mono_id(9.2))
                .text_color(col_text()),
        );
        if resp.changed() {
            app.org_context_dirty = true;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let saving = app.ctx_rx.is_some();
            if ui
                .add_enabled(!saving && app.org_context_dirty, |ui: &mut Ui| {
                    ghost_button(ui, if saving { "SAVING..." } else { "SAVE POLICY" }, saving)
                })
                .clicked()
            {
                save_org = true;
            }
            ui.label(mono(
                format!("{} / {max_chars}", app.org_context_draft.chars().count()),
                7.8,
                if app.org_context_draft.chars().count() > max_chars as usize {
                    col_red()
                } else {
                    col_faint()
                },
            ));
        });
        let Some(ctx) = &app.intel.context else {
            empty_hint(ui, "Context service unavailable.");
            return;
        };
        if !ctx.scopes.is_empty() {
            ui.add_space(6.0);
            hairline(ui);
            ui.add_space(4.0);
            ScrollArea::vertical()
                .id_salt("intel_context_scopes")
                .auto_shrink([false, true])
                .max_height(120.0)
                .show(ui, |ui| {
                    for scope in ctx.scopes.iter().take(12) {
                        let label = format!(
                            "{} / {}",
                            scope.user_id.as_deref().unwrap_or("*"),
                            scope.app_id.as_deref().unwrap_or("*")
                        );
                        item_box(ui, |ui| {
                            ui.label(mono(truncate(&label, 48), 8.0, col_faint()));
                            ui.add_space(2.0);
                            ui.add(
                                egui::Label::new(body(truncate(&scope.text, 150), 10.8, col_text()))
                                    .wrap(),
                            )
                            .on_hover_text(&scope.text);
                        });
                    }
                });
        }
    });
    if save_org {
        app.save_org_context();
    }
}

fn dreaming_card(app: &mut App, ui: &mut Ui) {
    let mut trigger: Option<bool> = None;
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let right = match &app.intel.dreaming {
            Some(d) if d.running => "ACTIVE".to_string(),
            Some(d) if d.enabled => "ENABLED (IDLE)".to_string(),
            Some(_) => "DISABLED".to_string(),
            None => "ADMIN ONLY".to_string(),
        };
        section_head(ui, "03", "DREAMING WORKER", &right);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 5.0);
            if let Some(d) = &app.intel.dreaming {
                chip(
                    ui,
                    if d.enabled { "enabled" } else { "off" },
                    if d.enabled { col_mint() } else { col_dim() },
                    false,
                );
                let interval_min = (d.interval_seconds / 60.0).round() as u64;
                ui.label(mono(
                    format!(
                        "{} RUNS  /  {} MIN INTERVAL  /  MAX {} REVIEWS",
                        d.runs, interval_min, d.max_reviews_per_cycle
                    ),
                    8.0,
                    col_faint(),
                ));
                if let Some(last) = d.last_run.as_deref() {
                    ui.label(mono(format!("LAST {}", truncate(last, 19)), 8.0, col_dim()));
                }
            } else {
                ui.label(mono(
                    "Suggestion-only duplicate & stale-summary scanner (zero LLM calls).",
                    8.4,
                    col_dim(),
                ));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let busy = app.dream_running;
                if ui
                    .add_enabled(!busy, |ui: &mut Ui| {
                        ghost_button(ui, if busy { "RUNNING..." } else { "RUN NOW" }, busy)
                    })
                    .clicked()
                {
                    trigger = Some(false);
                }
                if ui
                    .add_enabled(!busy, |ui: &mut Ui| ghost_button(ui, "DRY RUN", false))
                    .clicked()
                {
                    trigger = Some(true);
                }
            });
        });
        if let Some(err) = app
            .intel
            .dreaming
            .as_ref()
            .and_then(|d| d.last_error.as_deref())
        {
            ui.add_space(4.0);
            ui.label(mono(format!("Last error: {}", truncate(err, 160)), 8.0, col_red()));
        }
    });
    if let Some(dry_run) = trigger {
        app.run_dreaming(dry_run);
    }
}

fn core_memory_card(app: &mut App, ui: &mut Ui) {
    let mut reload = false;
    let mut save = false;
    let mut delete_name: Option<String> = None;
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let budget = format!(
            "{} / {} CHARS",
            app.ops.core_total_chars,
            app.ops.core_max_chars.max(1200)
        );
        section_head(ui, "3A", "CORE MEMORY BLOCKS", &budget);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
            filter_input(ui, "app", "app scope (blank=global)", &mut app.ops.core_app, 200.0);
            filter_input(ui, "block", "rules / architecture / state", &mut app.ops.core_block_name, 200.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let busy = app.ops.core_loading;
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
        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::multiline(&mut app.ops.core_block_text)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text(
                    egui::RichText::new("Durable rules/preferences kept compact inside the budget...")
                        .font(mono_id(9.0))
                        .color(col_faint()),
                )
                .font(mono_id(9.2))
                .text_color(col_text()),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let busy = app.ops.core_action_rx.is_some();
            if ui
                .add_enabled(!busy && !app.ops.core_block_text.trim().is_empty(), |ui: &mut Ui| {
                    primary_button(ui, if busy { "SAVING..." } else { "SAVE BLOCK" })
                })
                .clicked()
            {
                save = true;
            }
            for preset in ["rules", "architecture", "preferences", "state"] {
                if ghost_button(ui, preset, app.ops.core_block_name == preset).clicked() {
                    app.ops.core_block_name = preset.to_string();
                    if let Some(existing) = app.ops.core_blocks.iter().find(|b| b.block == preset) {
                        app.ops.core_block_text = existing.text.clone();
                    }
                }
            }
        });
        if let Some(err) = app.ops.core_error.as_deref() {
            ui.add_space(4.0);
            ui.label(mono(format!("Core memory: {err}"), 8.2, col_gold()));
        }
        if !app.ops.core_blocks.is_empty() {
            ui.add_space(6.0);
            hairline(ui);
            ui.add_space(4.0);
            for b in &app.ops.core_blocks {
                item_box(ui, |ui| {
                    ui.horizontal(|ui| {
                        chip(ui, &b.block, col_accent(), false);
                        if let Some(a) = b.app_id.as_deref() {
                            chip(ui, a, col_dim(), false);
                        }
                        ui.label(mono(format!("{} chars", b.chars), 7.8, col_faint()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ghost_button(ui, "DELETE", false).clicked() {
                                delete_name = Some(b.block.clone());
                            }
                        });
                    });
                    ui.add(egui::Label::new(body(&b.text, 10.8, col_text())).wrap());
                });
            }
        }
    });
    if reload {
        app.load_core_blocks();
    }
    if save {
        app.save_core_block();
    }
    if let Some(name) = delete_name {
        app.remove_core_block(name);
    }
}

fn reflect_card(app: &mut App, ui: &mut Ui) {
    let mut run = false;
    let mut promote_rule: Option<String> = None;
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let right = app
            .ops
            .reflect
            .as_ref()
            .map(|r| format!("{} OBS  /  {} LLM CALLS", r.observations.len(), r.llm_calls))
            .unwrap_or_else(|| "ZERO LLM CALLS".to_string());
        section_head(ui, "3B", "REFLECT (PATTERN DISTILLATION)", &right);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
            filter_input(ui, "app", "app scope (optional)", &mut app.ops.reflect_app, 210.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let busy = app.ops.reflect_loading;
                if ui
                    .add_enabled(!busy, |ui: &mut Ui| {
                        ghost_button(ui, if busy { "ANALYZING..." } else { "RUN REFLECT" }, busy)
                    })
                    .clicked()
                {
                    run = true;
                }
            });
        });
        if let Some(err) = app.ops.reflect_error.as_deref() {
            ui.add_space(4.0);
            ui.label(mono(format!("Reflect: {err}"), 8.2, col_gold()));
        }
        if let Some(res) = app.ops.reflect.as_ref() {
            ui.add_space(4.0);
            ui.label(mono(
                format!(
                    "Scanned {} memories into {} clusters ({} recurring patterns).",
                    res.considered, res.clusters_total, res.observations.len()
                ),
                8.0,
                col_faint(),
            ));
            ui.add_space(4.0);
            if res.observations.is_empty() {
                empty_hint(ui, "No recurring patterns found for this scope.");
            } else {
                ScrollArea::vertical()
                    .id_salt("intel_reflect_scroll")
                    .auto_shrink([false, true])
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for obs in &res.observations {
                            item_box(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &obs.kind, kind_color(&obs.kind), false);
                                    chip(ui, &format!("x{}", obs.frequency), col_cyan(), false);
                                    ui.label(mono(
                                        format!("{:.0}%  [{}]", obs.confidence * 100.0, obs.keywords.join(", ")),
                                        7.8,
                                        col_faint(),
                                    ));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ghost_button(ui, "TO CORE", false).clicked() {
                                            promote_rule = Some(obs.rule.clone());
                                        }
                                    });
                                });
                                ui.add_space(2.0);
                                ui.add(egui::Label::new(body(&obs.rule, 10.8, col_text())).wrap());
                            });
                        }
                    });
            }
        } else {
            empty_hint(ui, "Click RUN REFLECT to distill recurring errors/learnings into reusable rules.");
        }
    });
    if run {
        app.run_reflect();
    }
    if let Some(rule) = promote_rule {
        app.ops.core_block_name = "rules".to_string();
        app.ops.core_block_text = rule;
        app.toast_info("Loaded into Core Memory", "Review and click SAVE BLOCK to store.");
    }
}

fn review_card(app: &mut App, ui: &mut Ui) {
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        section_head(
            ui,
            "04",
            "REVIEW QUEUE",
            &format!("{} PENDING", app.intel.review_total),
        );
        if app.intel.review.is_empty() {
            empty_hint(
                ui,
                "No pending suggestions. Confirmed relations update retrieval; suggestions stay visible.",
            );
            return;
        }
        let pending = app.review_pending.clone();
        let any_busy = app.review_rx.is_some();
        let mut decision: Option<(String, &'static str)> = None;
        ui.add_space(4.0);
        ScrollArea::vertical()
            .id_salt("intel_review_items")
            .auto_shrink([false, true])
            .max_height(260.0)
            .show(ui, |ui| {
                for item in app.intel.review.iter().take(20) {
                    let busy = pending.as_deref() == Some(item.id.as_str());
                    let summary = item.summary();
                    item_box(ui, |ui| {
                        ui.horizontal(|ui| {
                            chip(ui, &item.kind, col_gold(), false);
                            ui.label(mono(item.status.to_uppercase(), 7.8, col_faint()));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if ui
                                    .add_enabled(
                                        !any_busy,
                                        |ui: &mut Ui| {
                                            ghost_button(
                                                ui,
                                                if busy { "WORKING..." } else { "DECLINE" },
                                                false,
                                            )
                                        },
                                    )
                                    .clicked()
                                {
                                    decision = Some((item.id.clone(), "decline"));
                                }
                                if ui
                                    .add_enabled(!any_busy, |ui: &mut Ui| {
                                        ghost_button(ui, "APPROVE", false)
                                    })
                                    .clicked()
                                {
                                    decision = Some((item.id.clone(), "approve"));
                                }
                            });
                        });
                        ui.add_space(3.0);
                        ui.add(
                            egui::Label::new(body(truncate(&summary, 220), 11.2, col_text()))
                                .wrap(),
                        )
                        .on_hover_text(&summary);
                    });
                }
            });
        if let Some((id, action)) = decision {
            app.decide_review(id, action);
        }
    });
}

fn relations_card(app: &App, ui: &mut Ui) {
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(BOTTOM_CARD_MIN_H);
        section_head(
            ui,
            "05",
            "RELATIONS",
            &format!("{} TRACKED", app.intel.relations_total),
        );
        if app.intel.relations.is_empty() {
            empty_hint(ui, "No relation suggestions yet.");
            return;
        }
        ui.add_space(4.0);
        ScrollArea::vertical()
            .id_salt("intel_relation_items")
            .auto_shrink([false, true])
            .max_height(220.0)
            .show(ui, |ui| {
                for rel in app.intel.relations.iter().take(14) {
                    let color = match rel.status.as_str() {
                        "confirmed" => col_mint(),
                        "declined" => col_red(),
                        _ => col_gold(),
                    };
                    item_box(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
                            chip(ui, &rel.relation, super::graph::relation_color(&rel.relation, false), false);
                            chip(ui, &rel.status, color, false);
                            ui.label(mono(format!("{:.2}", rel.confidence), 8.0, col_faint()));
                        });
                        ui.add_space(2.0);
                        ui.label(mono(
                            truncate(
                                &format!("{} -> {}", short_id(&rel.src_id), short_id(&rel.dst_id)),
                                52,
                            ),
                            8.2,
                            col_dim(),
                        ));
                        if let Some(reason) = rel.reason.as_deref() {
                            if !reason.trim().is_empty() {
                                ui.add_space(2.0);
                                ui.add(
                                    egui::Label::new(body(truncate(reason, 140), 10.6, col_faint()))
                                        .wrap(),
                                );
                            }
                        }
                    });
                }
            });
    });
}

fn documents_card(app: &App, ui: &mut Ui) {
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(BOTTOM_CARD_MIN_H);
        section_head(
            ui,
            "06",
            "DOCUMENTS",
            &format!("{} INDEXED", app.intel.documents_total),
        );
        if app.intel.documents.is_empty() {
            empty_hint(ui, "No documents. POST /v1/documents/ to index one.");
            return;
        }
        ui.add_space(4.0);
        ScrollArea::vertical()
            .id_salt("intel_document_items")
            .auto_shrink([false, true])
            .max_height(220.0)
            .show(ui, |ui| {
                for doc in app.intel.documents.iter().take(14) {
                    let color = if doc.status.starts_with("ready") {
                        col_mint()
                    } else {
                        col_gold()
                    };
                    item_box(ui, |ui| {
                        ui.horizontal(|ui| {
                            chip(ui, &doc.status, color, false);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(mono(format!("{} CHUNKS", doc.chunk_count), 8.0, col_faint()));
                            });
                        });
                        ui.add_space(3.0);
                        ui.add(
                            egui::Label::new(body(truncate(&doc.title, 110), 11.2, col_text()))
                                .wrap(),
                        )
                        .on_hover_text(&doc.title);
                        ui.add_space(2.0);
                        ui.label(mono(
                            truncate(
                                &format!(
                                    "{}  /  {}",
                                    doc.app_id.as_deref().unwrap_or("-"),
                                    short_id(&doc.doc_id)
                                ),
                                56,
                            ),
                            8.0,
                            col_dim(),
                        ));
                    });
                }
            });
    });
}

fn short_id(value: &str) -> String {
    let mut chars = value.chars();
    let head: String = chars.by_ref().take(8).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}
