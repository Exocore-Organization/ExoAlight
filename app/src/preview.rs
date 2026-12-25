//! Shared preview controls for the portrait and landscape transports.
use crate::{
    state::{EditorState, InspectorTab, LayerKind},
    theme,
    widgets::{self, Icon},
};
use eframe::egui::{self, Align2, Pos2, Rect, Sense, Shape, Stroke, Vec2};

pub fn camera_icon(active: bool) -> Icon {
    if active {
        Icon::CameraFilled
    } else {
        Icon::CameraOff
    }
}

pub fn button(ui: &mut egui::Ui, state: &mut EditorState, rect: Rect) {
    let p = theme::palette();
    let response = ui.interact(rect, ui.make_persistent_id("preview-tools"), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 5., p.surface_hover);
    }
    widgets::paint_icon(
        ui.painter(),
        Icon::Preview(state.stage_tools),
        Rect::from_center_size(rect.center(), Vec2::splat(21.)),
        p.text,
    );
    if response.on_hover_text("Preview tools").clicked() {
        state.stage_tools = !state.stage_tools;
        ui.ctx().request_repaint();
    }
    if !state
        .selected()
        .is_some_and(|l| l.kind == LayerKind::Camera)
    {
        state.camera_hint_until = None;
        return;
    }
    if state.stage_tools || state.camera_view {
        state.camera_hint_until = Some(0.);
        return;
    }
    if !state.inspector_open
        || state.is_multi()
        || state.playing
        || !matches!(state.tab, InspectorTab::Camera | InspectorTab::LayerActions)
    {
        return;
    }
    let now = ui.input(|i| i.time);
    let remaining = *state.camera_hint_until.get_or_insert(now + 7.) - now;
    if remaining > 0. {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(remaining));
        camera_hint(ui, rect);
    }
}

fn camera_hint(ui: &egui::Ui, button: Rect) {
    let p = theme::palette();
    let paint = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        ui.make_persistent_id("camera-hint"),
    ));
    let right = button.right() - 2.;
    let width = (right - ui.max_rect().left() - 5.).min(220.);
    if width < 146. {
        return;
    }
    let text = paint.layout(
        "To see from the camera's point of view, open this panel and turn on Active Camera View."
            .into(),
        theme::font_regular(12.),
        p.text,
        width - 32.,
    );
    let tip = button.center_top();
    let height = text.size().y + 64.;
    let card = Rect::from_min_size(
        Pos2::new(right - width, tip.y - height - 9.),
        Vec2::new(width, height),
    );
    if card.top() < ui.ctx().content_rect().top() {
        return;
    }
    paint.rect_filled(card.translate(Vec2::Y * 2.), 6., p.shadow_color);
    paint.rect_filled(card, 6., p.card);
    paint.add(Shape::convex_polygon(
        vec![tip, tip + Vec2::new(-6., -10.), tip + Vec2::new(6., -10.)],
        p.card,
        Stroke::NONE,
    ));
    for (i, (icon, size, color)) in [
        (Icon::Preview(false), 21., p.text),
        (Icon::Play, 17., p.text_muted),
        (Icon::CameraOff, 28., p.text),
        (Icon::Play, 17., p.text_muted),
        (Icon::CameraFilled, 28., p.accent),
    ]
    .into_iter()
    .enumerate()
    {
        let center = card.center_top() + Vec2::new((i as f32 - 2.) * (width / 7.), 28.);
        widgets::paint_icon(
            &paint,
            icon,
            Rect::from_center_size(center, Vec2::splat(size)),
            color,
        );
    }
    paint.galley(card.min + Vec2::new(16., 52.), text, p.text);
}

pub fn rail(ui: &mut egui::Ui, state: &mut EditorState, side: Rect) {
    let p = theme::palette();
    ui.painter().rect_filled(side, 0., p.surface_hover);
    ui.interact(
        side,
        ui.make_persistent_id("preview-background"),
        Sense::click(),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt("preview-rail")
            .max_rect(side),
        |ui| {
            ui.set_clip_rect(side.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    let h = side.height().max(196.);
                    let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(side.width(), h));
                    ui.set_min_size(rect.size());
                    let step = ((h - 8.) / 7.).min(33.);
                    let zoom = Rect::from_min_max(
                        rect.left_bottom() + Vec2::new(4., -3. * step - 4.),
                        rect.right_bottom() - Vec2::splat(4.),
                    );
                    let stride = ((zoom.top() - rect.top() - 4.) / 4.).min(61.);
                    let tool = |i: usize, icon: Icon, active: bool, label: &str| {
                        let center = rect.center_top() + Vec2::Y * ((i as f32 + 0.5) * stride);
                        let cell = Rect::from_center_size(center, Vec2::new(side.width(), stride));
                        let res = ui.interact(cell, ui.make_persistent_id(label), Sense::click());
                        if res.hovered() {
                            ui.painter().rect_filled(cell.shrink(2.), 5., p.card);
                        }
                        widgets::paint_icon(
                            ui.painter(),
                            icon,
                            Rect::from_center_size(center, Vec2::splat([26., 20., 26., 28.][i])),
                            if active { p.accent } else { p.text },
                        );
                        res.on_hover_text(label).clicked()
                    };
                    if tool(0, Icon::Mask, false, "Fit composition") {
                        state.zoom_pct = 100;
                    }
                    if tool(1, Icon::Grid, state.show_grid, "Grid") {
                        state.show_grid = !state.show_grid;
                    }
                    if tool(2, Icon::Layers, state.is_multi(), "Multi-select") {
                        if state.is_multi() {
                            state.multi_select_mode = false;
                            state.select_layer(state.selected_layer.clone());
                        } else {
                            state.multi_select_mode = true;
                            state.inspector_open = false;
                        }
                        state.ms_align_open = false;
                    }
                    if tool(
                        3,
                        camera_icon(state.camera_view),
                        state.camera_view,
                        "Active Camera View",
                    ) {
                        state.camera_view = !state.camera_view;
                    }
                    // Preview quality cycle
                    let q_label = if state.preview_quality < 0.0 { "Auto" } else if state.preview_quality >= 0.99 { "Full" } else if state.preview_quality >= 0.74 { "3/4" } else if state.preview_quality >= 0.49 { "1/2" } else { "1/4" };
                    let q_center = rect.center_top() + Vec2::Y * ((4.5) * stride);
                    let q_cell = Rect::from_center_size(q_center, Vec2::new(side.width(), stride * 0.8));
                    let q_res = ui.interact(q_cell, ui.make_persistent_id("preview-quality"), Sense::click());
                    if q_res.hovered() { ui.painter().rect_filled(q_cell.shrink(2.), 5., p.card); }
                    ui.painter().text(q_center, Align2::CENTER_CENTER, q_label, theme::font_semibold(10.), if q_res.hovered(){p.accent}else{p.text});
                    if q_res.on_hover_text("Preview quality: Auto/Full/3/4/1/2/1/4").clicked() {
                        state.preview_quality = if state.preview_quality < 0.0 { 1.0 }
                            else if state.preview_quality >= 0.99 { 0.75 }
                            else if state.preview_quality >= 0.74 { 0.5 }
                            else if state.preview_quality >= 0.49 { 0.25 }
                            else { -1.0 };
                        let name = if state.preview_quality < 0.0 {"Auto"} else if state.preview_quality >= 0.99 {"Full"} else if state.preview_quality >= 0.74 {"3/4"} else if state.preview_quality >= 0.49 {"1/2"} else {"1/4"};
                        state.status = Some(format!("Preview quality: {name}"));
                    }
                    // Pre-render
                    let pr_center = rect.center_top() + Vec2::Y * ((5.3) * stride);
                    let pr_cell = Rect::from_center_size(pr_center, Vec2::new(side.width(), stride * 0.8));
                    let pr_res = ui.interact(pr_cell, ui.make_persistent_id("prerender"), Sense::click());
                    if pr_res.hovered() { ui.painter().rect_filled(pr_cell.shrink(2.), 5., p.card); }
                    ui.painter().text(pr_center, Align2::CENTER_CENTER, "PR", theme::font_semibold(10.), if state.preview_cache_frames.len() > 1 { egui::Color32::from_rgb(80,210,120) } else { p.text });
                    if pr_res.on_hover_text("Pre-render preview (RAM cache)").clicked() {
                        state.prerender_requested = true;
                    }
                    // Motion blur toggle
                    let mb_center = rect.center_top() + Vec2::Y * ((6.1) * stride);
                    let mb_cell = Rect::from_center_size(mb_center, Vec2::new(side.width(), stride * 0.8));
                    let mb_res = ui.interact(mb_cell, ui.make_persistent_id("motion-blur"), Sense::click());
                    if mb_res.hovered() { ui.painter().rect_filled(mb_cell.shrink(2.), 5., p.card); }
                    let mb_on = state.motion_blur_samples > 1;
                    ui.painter().text(mb_center, Align2::CENTER_CENTER, "MB", theme::font_semibold(10.), if mb_on { p.accent } else { p.text });
                    if mb_res.on_hover_text("Motion blur (export/preview render)").clicked() {
                        state.motion_blur_samples = if mb_on { 1 } else { 6 };
                        state.project.metadata.insert("exoalign.motion_blur_samples".into(), serde_json::json!(state.motion_blur_samples));
                        state.status = Some(if mb_on { "Motion blur off".into() } else { "Motion blur on (6 samples)".into() });
                    }
                    ui.painter().rect_filled(zoom, 4., p.panel);
                    for (i, (label, title)) in [
                        ("+".to_owned(), "Zoom in"),
                        (format!("{}%", state.zoom_pct), "Reset zoom"),
                        ("−".to_owned(), "Zoom out"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let center = zoom.center_top() + Vec2::Y * ((i as f32 + 0.5) * step);
                        let cell = Rect::from_center_size(center, Vec2::new(side.width(), step));
                        let res = ui.interact(cell, ui.make_persistent_id(title), Sense::click());
                        ui.painter().text(
                            center,
                            Align2::CENTER_CENTER,
                            label,
                            theme::font_regular(if i == 1 { 10. } else { 17. }),
                            if res.hovered() { p.accent } else { p.text },
                        );
                        if res.on_hover_text(title).clicked() {
                            state.zoom_pct = match i {
                                0 => (state.zoom_pct + 10).min(300),
                                1 => 100,
                                _ => state.zoom_pct.saturating_sub(10).max(40),
                            };
                        }
                    }
                });
        },
    );
}
