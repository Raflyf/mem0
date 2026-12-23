use crate::app::App;
use crate::theme::*;
use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Response, ScrollArea,
    Sense, Stroke, TextEdit, Ui, Vec2,
};

pub mod entities;
pub mod graph;
pub mod intel;
pub mod memories;
pub mod overview;
pub mod requests;
pub mod settings;

pub use entities::{entities, entity_drawer};
pub use intel::intel;
pub use memories::{memories, memory_drawer};
pub use overview::overview;
pub use requests::requests;
pub use settings::settings;

pub fn card() -> Frame {
    Frame::new()
        .fill(col_surface())
        .stroke(Stroke::new(1.0, col_rule_soft()))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::same(14))
}

pub fn inset() -> Frame {
    Frame::new()
        .fill(col_ink())
        .stroke(Stroke::new(1.0, col_rule_soft()))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(10))
}

/// Standard scrollable page body with consistent gutters.
pub fn page(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            Frame::new()
                .inner_margin(Margin {
                    left: 18,
                    right: 18,
                    top: 12,
                    bottom: 22,
                })
                .show(ui, |ui| {
                    add(ui);
                });
        });
}

/// Page masthead: eyebrow, large title, right-side metadata.
pub fn masthead(ui: &mut Ui, eyebrow: &str, title: &str, right: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.text(
        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
        egui::Align2::LEFT_TOP,
        eyebrow.to_uppercase(),
        mono_id(8.2),
        col_accent_dim(),
    );
    // Keep the title and the right-hand meta from colliding on narrow windows.
    let right_room = if right.is_empty() {
        0.0
    } else {
        (rect.width() * 0.38).clamp(90.0, 320.0)
    };
    let title_room = (rect.width() - 10.0 - right_room).max(80.0);
    p.text(
        Pos2::new(rect.left() + 2.0, rect.top() + 14.0),
        egui::Align2::LEFT_TOP,
        truncate(title, fit_chars(title_room, 24.0)),
        disp(24.0, col_text()),
        col_text(),
    );
    if !right.is_empty() {
        p.text(
            Pos2::new(rect.right() - 2.0, rect.center().y + 5.0),
            egui::Align2::RIGHT_CENTER,
            truncate(&right.to_uppercase(), fit_chars(right_room, 8.4)),
            mono_id(8.4),
            col_faint(),
        );
    }
}

/// Section label row inside a card: index tag + title + optional right meta.
pub fn section_head(ui: &mut Ui, tag: &str, title: &str, right: &str) -> Rect {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::hover());
    let p = ui.painter_at(rect);
    let tag_rect = paint_pill(
        &p,
        Pos2::new(rect.left(), rect.top() + 4.0),
        tag,
        col_accent_dim(),
        false,
    );
    let right_room = if right.is_empty() {
        0.0
    } else {
        (rect.width() * 0.34).clamp(70.0, 260.0)
    };
    let title_x = tag_rect.right() + 8.0;
    let title_room = (rect.right() - 8.0 - right_room - title_x).max(60.0);
    p.text(
        Pos2::new(title_x, rect.center().y - 0.5),
        egui::Align2::LEFT_CENTER,
        truncate(title, fit_chars(title_room, 13.2)),
        disp(13.2, col_text()),
        col_text(),
    );
    if !right.is_empty() {
        p.text(
            Pos2::new(rect.right(), rect.center().y - 0.5),
            egui::Align2::RIGHT_CENTER,
            truncate(&right.to_uppercase(), fit_chars(right_room, 8.0)),
            mono_id(8.0),
            col_faint(),
        );
    }
    rect
}

/// Small inline status pill drawn into a horizontal layout.
pub fn chip(ui: &mut Ui, text: &str, color: Color32, filled: bool) {
    let txt_color = if filled { col_on_accent() } else { color };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_uppercase(), mono_id(8.4), txt_color);
    let size = galley.size() + Vec2::new(14.0, 6.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    if filled {
        let t = anim_bool(
            ui.ctx(),
            ui.id().with(("chip", text, color.to_array())),
            true,
            0.18,
        );
        p.rect_filled(
            rect,
            CornerRadius::same(4),
            lerp_color(tint(color, 120), color, t),
        );
        p.galley(rect.center() - galley.size() / 2.0, galley, txt_color);
    } else {
        p.rect_filled(rect, CornerRadius::same(3), tint(color, 16));
        p.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0, tint(color, 85)),
            egui::StrokeKind::Inside,
        );
        p.galley(rect.center() - galley.size() / 2.0, galley, color);
    }
}

/// Filter input with a leading tag. Returns the TextEdit response.
pub fn filter_input(ui: &mut Ui, tag: &str, hint: &str, text: &mut String, width: f32) -> Response {
    let resp = ui
        .allocate_ui_with_layout(
            Vec2::new(width, 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                Frame::new()
                    .fill(col_ink())
                    .stroke(Stroke::new(1.0, col_rule()))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(9, 5))
                    .show(ui, |ui| {
                        ui.set_width(width - 20.0);
                        ui.label(mono(tag.to_uppercase(), 7.8, col_faint()));
                        ui.add_space(3.0);
                        ui.add(
                            TextEdit::singleline(text)
                                .hint_text(
                                    egui::RichText::new(hint)
                                        .font(mono_id(10.0))
                                        .color(col_faint()),
                                )
                                .font(mono_id(10.2))
                                .text_color(col_text())
                                .frame(Frame::NONE)
                                .desired_width(width - 72.0),
                        )
                    })
                    .inner
            },
        )
        .inner;
    resp
}

/// Flat ghost button.
pub fn ghost_button(ui: &mut Ui, label: &str, active: bool) -> Response {
    // Lay the text out with PLACEHOLDER so `Painter::galley` can apply the
    // animated fallback color. Laying it out with a concrete color made the
    // label ignore hover/active states (dim text on an accent fill).
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), mono_id(9.2), Color32::PLACEHOLDER);
    let size = Vec2::new(galley.size().x + 20.0, 28.0);
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter_at(rect);
    let hover_t = anim_bool(ui.ctx(), resp.id.with("hover"), enabled && resp.hovered(), 0.13);
    let active_t = anim_bool(ui.ctx(), resp.id.with("active"), active, 0.18);
    let base = lerp_color(col_card(), col_card_hi(), hover_t);
    let fill = if enabled {
        lerp_color(base, col_accent(), active_t)
    } else {
        tint(col_card(), 120)
    };
    p.rect_filled(rect, CornerRadius::same(5), fill);
    let stroke = if enabled {
        lerp_color(
            lerp_color(col_rule(), col_accent_dim(), hover_t),
            col_accent(),
            active_t,
        )
    } else {
        col_rule_soft()
    };
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );
    let base_txt = lerp_color(col_text(), Color32::WHITE, hover_t * 0.35);
    let txt = if enabled {
        lerp_color(base_txt, col_on_accent(), active_t)
    } else {
        col_faint()
    };
    p.galley(rect.center() - galley.size() / 2.0, galley, txt);
    resp
}

/// Horizontal segmented control. Returns the newly selected index if changed.
pub fn segmented(ui: &mut Ui, options: &[&str], current: usize) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, opt) in options.iter().enumerate() {
            if ghost_button(ui, opt, i == current).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

/// End cap of a card: thin hairline.
pub fn hairline(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter_at(rect).hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, col_rule_soft()),
    );
}

pub fn divider_label(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(mono(text.to_uppercase(), 7.8, col_faint()));
}

pub fn kv_row(ui: &mut Ui, key: &str, value: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
    let p = ui.painter_at(rect);
    let key_room = (w * 0.38).clamp(60.0, 220.0);
    let value_room = (w - key_room - 12.0).max(40.0);
    p.text(
        Pos2::new(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        truncate(&key.to_uppercase(), fit_chars(key_room, 8.0)),
        mono_id(8.0),
        col_faint(),
    );
    p.text(
        Pos2::new(rect.right(), rect.center().y),
        egui::Align2::RIGHT_CENTER,
        truncate(value, fit_chars(value_room, 9.6)),
        mono_id(9.6),
        col_text(),
    );
}

pub fn ensure_visible_selected(ui: &mut Ui, selected: bool) {
    if selected {
        ui.scroll_to_cursor(Some(Align::Center));
    }
}
