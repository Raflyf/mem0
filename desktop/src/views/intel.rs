//! Gateway intelligence extensions: profile, context, review queue, relations,
//! and documents. Read-only except review approve/decline.
use super::{card, chip, ghost_button, kv_row, masthead, section_head};
use crate::app::App;
use crate::theme::*;
use crate::widgets::kind_color;
use eframe::egui::{
    Align, CornerRadius, Frame, Layout, Margin, ScrollArea, Stroke, Ui,
};

pub fn intel(app: &mut App, ui: &mut Ui) {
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

    if app.intel_loading && app.intel.is_empty() {
        ui.add_space(12.0);
        ui.label(mono("Loading profile, context, documents and review queue...", 9.4, col_dim()));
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
                ui.label(mono(truncate(&joined, 220), 8.4, col_red()));
            });
        ui.add_space(6.0);
    }

    ui.columns(2, |cols| {
        profile_card(app, &mut cols[0]);
        context_card(app, &mut cols[1]);
    });
    review_card(app, ui);
    ui.columns(2, |cols| {
        relations_card(app, &mut cols[0]);
        documents_card(app, &mut cols[1]);
    });
}

fn empty_hint(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(mono(text, 9.0, col_dim()));
}

fn profile_card(app: &App, ui: &mut Ui) {
    card().show(ui, |ui| {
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
            ui.label(body(truncate(&profile.summary, 190), 12.0, col_text()));
            ui.add_space(4.0);
        }
        kv_row(ui, "Static facts", &profile.stats.static_count.to_string());
        kv_row(ui, "Dynamic facts", &profile.stats.dynamic.to_string());
        ui.add_space(4.0);
        ScrollArea::vertical()
            .id_salt("intel_profile_items")
            .max_height(150.0)
            .show(ui, |ui| {
                for item in profile
                    .static_items
                    .iter()
                    .take(4)
                    .chain(profile.dynamic.iter().take(4))
                {
                    let kind = item.kind.as_deref().unwrap_or("record");
                    ui.horizontal_wrapped(|ui| {
                        chip(ui, kind, kind_color(kind), false);
                        ui.label(body(truncate(&item.memory, 120), 11.2, col_text()));
                    });
                }
            });
        if !profile.buckets.is_empty() {
            let summary = profile
                .buckets
                .iter()
                .map(|(name, items)| format!("{name} {}", items.len()))
                .collect::<Vec<_>>()
                .join("  /  ");
            ui.label(mono(truncate(&summary, 96), 8.0, col_faint()));
        }
    });
}

fn context_card(app: &App, ui: &mut Ui) {
    card().show(ui, |ui| {
        let scopes = app
            .intel
            .context
            .as_ref()
            .map(|c| c.scopes.len())
            .unwrap_or(0);
        section_head(ui, "02", "CONTEXT", &format!("{scopes} SCOPES"));
        let Some(ctx) = &app.intel.context else {
            empty_hint(ui, "Context service unavailable.");
            return;
        };
        if ctx.org.text.trim().is_empty() {
            empty_hint(ui, "No organisation context set.");
        } else {
            ui.label(mono("ORG", 7.8, col_accent_dim()));
            ui.label(body(truncate(&ctx.org.text, 220), 11.4, col_text()));
            ui.add_space(6.0);
        }
        ScrollArea::vertical()
            .id_salt("intel_context_scopes")
            .max_height(150.0)
            .show(ui, |ui| {
                for scope in ctx.scopes.iter().take(8) {
                    let label = format!(
                        "{} / {}",
                        scope.user_id.as_deref().unwrap_or("*"),
                        scope.app_id.as_deref().unwrap_or("*")
                    );
                    ui.label(mono(truncate(&label, 44), 8.0, col_faint()));
                    ui.label(body(truncate(&scope.text, 130), 11.0, col_text()));
                    ui.add_space(3.0);
                }
            });
        kv_row(ui, "Max chars", &ctx.max_chars.to_string());
    });
}

fn review_card(app: &mut App, ui: &mut Ui) {
    card().show(ui, |ui| {
        section_head(
            ui,
            "03",
            "REVIEW QUEUE",
            &format!("{} PENDING", app.intel.review_total),
        );
        if app.intel.review.is_empty() {
            empty_hint(ui, "No pending suggestions. The dreaming worker is suggestion-only.");
            return;
        }
        let pending = app.review_pending.clone();
        let mut decision: Option<(String, &'static str)> = None;
        ScrollArea::vertical()
            .id_salt("intel_review_items")
            .max_height(250.0)
            .show(ui, |ui| {
                for item in app.intel.review.iter().take(20) {
                    Frame::new()
                        .fill(col_ink())
                        .stroke(Stroke::new(1.0, col_rule_soft()))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                chip(ui, &item.kind, col_gold(), false);
                                ui.label(mono(item.status.to_uppercase(), 7.8, col_faint()));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let busy =
                                        pending.as_deref() == Some(item.id.as_str());
                                    if ghost_button(
                                        ui,
                                        if busy { "WORKING..." } else { "DECLINE" },
                                        false,
                                    )
                                    .clicked()
                                        && !busy
                                    {
                                        decision = Some((item.id.clone(), "decline"));
                                    }
                                    if ghost_button(ui, "APPROVE", false).clicked() && !busy {
                                        decision = Some((item.id.clone(), "approve"));
                                    }
                                });
                            });
                            ui.label(body(truncate(&item.summary(), 190), 11.2, col_text()));
                        });
                    ui.add_space(4.0);
                }
            });
        if let Some((id, action)) = decision {
            app.decide_review(id, action);
        }
    });
}

fn relations_card(app: &App, ui: &mut Ui) {
    card().show(ui, |ui| {
        section_head(
            ui,
            "04",
            "RELATIONS",
            &format!("{} TRACKED", app.intel.relations_total),
        );
        if app.intel.relations.is_empty() {
            empty_hint(ui, "No relation suggestions yet.");
            return;
        }
        ScrollArea::vertical()
            .id_salt("intel_relation_items")
            .max_height(210.0)
            .show(ui, |ui| {
                for rel in app.intel.relations.iter().take(14) {
                    let color = match rel.status.as_str() {
                        "confirmed" => col_mint(),
                        "declined" => col_red(),
                        _ => col_gold(),
                    };
                    ui.horizontal(|ui| {
                        chip(ui, &rel.relation, kind_color(&rel.relation), false);
                        chip(ui, &rel.status, color, false);
                        ui.label(mono(
                            format!("{:.2}", rel.confidence),
                            8.0,
                            col_faint(),
                        ));
                    });
                    ui.label(mono(
                        truncate(
                            &format!("{} -> {}", short_id(&rel.src_id), short_id(&rel.dst_id)),
                            48,
                        ),
                        8.2,
                        col_dim(),
                    ));
                    if let Some(reason) = rel.reason.as_deref() {
                        ui.label(body(truncate(reason, 120), 10.8, col_faint()));
                    }
                    ui.add_space(4.0);
                }
            });
    });
}

fn documents_card(app: &App, ui: &mut Ui) {
    card().show(ui, |ui| {
        section_head(
            ui,
            "05",
            "DOCUMENTS",
            &format!("{} INDEXED", app.intel.documents_total),
        );
        if app.intel.documents.is_empty() {
            empty_hint(ui, "No documents. POST /v1/documents/ to index one.");
            return;
        }
        ScrollArea::vertical()
            .id_salt("intel_document_items")
            .max_height(210.0)
            .show(ui, |ui| {
                for doc in app.intel.documents.iter().take(14) {
                    ui.horizontal(|ui| {
                        let color = if doc.status.starts_with("ready") {
                            col_mint()
                        } else {
                            col_gold()
                        };
                        chip(ui, &doc.status, color, false);
                        ui.label(body(truncate(&doc.title, 90), 11.2, col_text()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(mono(
                                format!("{} CH", doc.chunk_count),
                                8.0,
                                col_faint(),
                            ));
                        });
                    });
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
                    ui.add_space(3.0);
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
