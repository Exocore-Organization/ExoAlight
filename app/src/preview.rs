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
                    // Keep the four tool cells at their established positions so
                    // muscle memory and the responsive UI tests stay stable.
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

                    // The bottom block has three fixed rows: preview quality +
                    // motion blur, zoom in/out, and the zoom percentage reset.
                    // Every hit target owns its own row so controls never overlap.
                    ui.painter().rect_filled(zoom, 4., p.panel);
                    let row_top = |row: f32| zoom.top() + row * step;
                    let half_left = Rect::from_min_max(
                        zoom.min + Vec2::new(1., 1.),
                        Pos2::new(zoom.center().x, row_top(1.) - 1.),
                    );
                    let half_right = Rect::from_min_max(
                        Pos2::new(zoom.center().x, zoom.top() + 1.),
                        Pos2::new(zoom.right() - 1., row_top(1.) - 1.),
                    );

                    // Preview quality cycle: Auto -> Full -> 3/4 -> 1/2 -> 1/4.
                    let q_label = crate::state::preview_quality_name(state.preview_quality);
                    let q_res = ui.interact(
                        half_left,
                        ui.make_persistent_id("preview-quality"),
                        Sense::click(),
                    );
                    if q_res.hovered() {
                        ui.painter().rect_filled(half_left, 3., p.card);
                    }
                    ui.painter().text(
                        half_left.center(),
                        Align2::CENTER_CENTER,
                        q_label,
                        theme::font_semibold(8.5),
                        if q_res.hovered() { p.accent } else { p.text },
                    );
                    if q_res
                        .on_hover_text(
                            "Preview quality: Auto / Full / 3/4 / 1/2 / 1/4\nAuto uses 1/2 while playing and Full when paused.",
                        )
                        .clicked()
                    {
                        state.preview_quality =
                            crate::state::next_preview_quality(state.preview_quality);
                        let name = crate::state::preview_quality_name(state.preview_quality);
                        state.status = Some(format!("Preview quality: {name}"));
                    }

                    // Motion blur toggle (rendered previews and frame exports).
                    let mb_on = state.motion_blur_samples > 1;
                    let mb_res = ui.interact(
                        half_right,
                        ui.make_persistent_id("motion-blur"),
                        Sense::click(),
                    );
                    if mb_res.hovered() {
                        ui.painter().rect_filled(half_right, 3., p.card);
                    }
                    ui.painter().text(
                        half_right.center(),
                        Align2::CENTER_CENTER,
                        "MB",
                        theme::font_semibold(9.),
                        if mb_on {
                            p.accent
                        } else if mb_res.hovered() {
                            p.accent
                        } else {
                            p.text_muted
                        },
                    );
                    if mb_res
                        .on_hover_text(
                            "Motion blur: averages 6 subframe samples in rendered previews and exports (live canvas shows the current frame)",
                        )
                        .clicked()
                    {
                        let samples = if mb_on {
                            1
                        } else {
                            crate::state::DEFAULT_MOTION_BLUR_SAMPLES
                        };
                        state.set_motion_blur_samples(samples);
                        state.status = Some(if mb_on {
                            "Motion blur off".into()
                        } else {
                            format!("Motion blur on ({samples} samples)")
                        });
                    }

                    let plus = Rect::from_min_max(
                        zoom.min + Vec2::new(1., step + 1.),
                        Pos2::new(zoom.center().x, row_top(2.) - 1.),
                    );
                    let minus = Rect::from_min_max(
                        Pos2::new(zoom.center().x, row_top(1.) + 1.),
                        Pos2::new(zoom.right() - 1., row_top(2.) - 1.),
                    );
                    for (target, label, title, delta) in [
                        (plus, "+", "Zoom in", 10i16),
                        (minus, "−", "Zoom out", -10i16),
                    ] {
                        let res = ui.interact(
                            target,
                            ui.make_persistent_id(title),
                            Sense::click(),
                        );
                        if res.hovered() {
                            ui.painter().rect_filled(target, 3., p.card);
                        }
                        ui.painter().text(
                            target.center(),
                            Align2::CENTER_CENTER,
                            label,
                            theme::font_regular(16.),
                            if res.hovered() { p.accent } else { p.text },
                        );
                        if res.on_hover_text(title).clicked() {
                            if delta > 0 {
                                state.zoom_pct = (state.zoom_pct + 10).min(300);
                            } else {
                                state.zoom_pct = state.zoom_pct.saturating_sub(10).max(40);
                            }
                        }
                    }
                    let reset = Rect::from_min_max(
                        Pos2::new(zoom.left() + 1., row_top(2.) + 1.),
                        Pos2::new(zoom.right() - 1., zoom.bottom() - 1.),
                    );
                    let reset_res = ui.interact(
                        reset,
                        ui.make_persistent_id("Reset zoom"),
                        Sense::click(),
                    );
                    if reset_res.hovered() {
                        ui.painter().rect_filled(reset, 3., p.card);
                    }
                    let zoom_label = format!("{}%", state.zoom_pct);
                    ui.painter().text(
                        reset.center(),
                        Align2::CENTER_CENTER,
                        zoom_label,
                        theme::font_regular(if state.zoom_pct >= 100 { 9. } else { 10. }),
                        if reset_res.hovered() { p.accent } else { p.text },
                    );
                    if reset_res.on_hover_text("Reset zoom").clicked() {
                        state.zoom_pct = 100;
                    }
                });
        },
    );
}
