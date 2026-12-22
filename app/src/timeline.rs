use crate::state::{EditorState, InspectorTab};
use crate::theme;
use crate::widgets::{self, Icon};
use eframe::egui::{self, Align, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};

const LABEL_WIDTH: f32 = 74.0;
const RULER_HEIGHT: f32 = 22.0;
const TRANSPORT_HEIGHT: f32 = 38.0;
const FOOTER_HEIGHT: f32 = 44.0;

pub fn draw(ui: &mut egui::Ui, state: &mut EditorState) {
    let palette = theme::palette();
    let panel = ui.available_rect_before_wrap();
    let painter = ui.painter_at(panel);
    painter.rect_filled(panel, 0.0, palette.panel);

    let screen_width = ui.ctx().input(|input| input.content_rect().width());
    let mobile = screen_width <= 600.0;
    let narrow = screen_width <= 900.0;
    let transport_height = if mobile { 64.0 } else { TRANSPORT_HEIGHT };
    let left_column = if narrow { 80.0 } else { 120.0 };
    let right_column = if narrow { 100.0 } else { 150.0 };
    let center_left = panel.left() + 12.0 + left_column;
    let center_right = panel.right() - 12.0 - right_column;
    let center_width = (center_right - center_left).max(0.0);
    let button_size = if mobile { 32.0 } else { 28.0 };
    let button_gap = if mobile {
        4.0
    } else {
        ((center_width - 112.0) / 3.0).clamp(0.0, 14.0)
    };
    let controls_width = button_size * 4.0 + button_gap * 3.0;
    let controls_left = if mobile {
        panel.center().x - controls_width * 0.5
    } else {
        (center_left + center_right - controls_width) * 0.5
    };
    let transport_center_y = panel.top() + if mobile { 16.0 } else { transport_height * 0.5 };
    let controls_top = if mobile {
        panel.top() + 32.0
    } else {
        transport_center_y - 13.0
    };
    let control_rect = |index: f32| {
        Rect::from_min_size(
            Pos2::new(
                controls_left + index * (button_size + button_gap),
                controls_top,
            ),
            Vec2::new(button_size, if mobile { 30.0 } else { 26.0 }),
        )
    };
    ui.painter().text(
        Pos2::new(panel.left() + 12.0, transport_center_y),
        Align2::LEFT_CENTER,
        state.timecode(),
        egui::FontId::monospace(if mobile { 10.0 } else { 12.0 }),
        palette.text_muted,
    );

    if widgets::transport_button(ui, control_rect(0.0), Icon::Start, 15.0, false, "Start").clicked()
    {
        state.playhead_sec = 0.0;
    }
    if widgets::transport_button(
        ui,
        control_rect(1.0),
        if state.playing {
            Icon::Pause
        } else {
            Icon::Play
        },
        17.0,
        state.playing,
        "Play / Pause",
    )
    .clicked()
    {
        state.playing = !state.playing;
    }
    if widgets::transport_button(ui, control_rect(2.0), Icon::End, 15.0, false, "End").clicked() {
        state.playhead_sec = state.duration_sec;
    }
    if widgets::transport_button(
        ui,
        control_rect(3.0),
        Icon::Bookmark,
        14.0,
        false,
        "Add Marker",
    )
    .clicked()
    {
        state.add_marker();
    }

    let add_rect = Rect::from_min_size(
        Pos2::new(
            panel.right() - 12.0 - 52.0,
            if mobile {
                panel.top() + 4.0
            } else {
                transport_center_y - 12.0
            },
        ),
        Vec2::new(52.0, 24.0),
    );
    let add_response = ui.interact(
        add_rect,
        ui.make_persistent_id("transport-add-layer"),
        Sense::click(),
    );
    ui.painter().rect_filled(
        add_rect,
        12.0,
        Color32::from_rgba_unmultiplied(0, 200, 150, if add_response.hovered() { 56 } else { 31 }),
    );
    ui.painter().rect_stroke(
        add_rect,
        12.0,
        Stroke::new(1.5, Color32::from_rgba_unmultiplied(0, 200, 150, 77)),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        add_rect.center(),
        Align2::CENTER_CENTER,
        "+ Add",
        egui::FontId::proportional(11.0),
        palette.accent,
    );
    if add_response.on_hover_text("Add Layer").clicked() {
        state.tab = if state.tab == InspectorTab::Add {
            InspectorTab::Camera
        } else {
            InspectorTab::Add
        };
        state.inspector_open = true;
    }
    let loop_rect = Rect::from_min_size(
        Pos2::new(
            if mobile {
                panel.left() + 12.0
            } else {
                add_rect.left() - 8.0 - 28.0
            },
            controls_top,
        ),
        Vec2::new(28.0, 26.0),
    );
    if widgets::transport_button(ui, loop_rect, Icon::Loop, 14.0, state.looping, "Loop").clicked() {
        state.looping = !state.looping;
    }
    painter.line_segment(
        [
            Pos2::new(panel.left(), panel.top() + transport_height),
            Pos2::new(panel.right(), panel.top() + transport_height),
        ],
        Stroke::new(1.0, palette.border),
    );
    ui.add_space(transport_height + RULER_HEIGHT);

    let timeline_area = Rect::from_min_max(
        Pos2::new(panel.left(), panel.top() + transport_height),
        Pos2::new(panel.right(), panel.bottom() - FOOTER_HEIGHT),
    );
    draw_ruler(ui, state, timeline_area);
    draw_layers(ui, state, timeline_area);
    draw_playhead(ui, state, timeline_area);
    draw_footer(ui, state, panel);
}

fn ruler_rect(area: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(area.left() + LABEL_WIDTH, area.top()),
        Pos2::new(area.right(), area.top() + RULER_HEIGHT),
    )
}

fn draw_ruler(ui: &mut egui::Ui, state: &mut EditorState, area: Rect) {
    let palette = theme::palette();
    let ruler = ruler_rect(area);
    let painter = ui.painter_at(ruler);
    painter.rect_filled(ruler, 0.0, palette.canvas);
    let step = 8.0;
    let mut x = ruler.left();
    while x <= ruler.right() {
        let major = ((x - ruler.left()) / step).round() as i32 % 5 == 0;
        painter.line_segment(
            [
                Pos2::new(x, ruler.bottom() - if major { 10.0 } else { 5.0 }),
                Pos2::new(x, ruler.bottom()),
            ],
            Stroke::new(
                1.0,
                if major {
                    palette.text_dim.gamma_multiply(0.65)
                } else {
                    palette.text_dim.gamma_multiply(0.35)
                },
            ),
        );
        x += step;
    }
    for marker in &state.markers {
        let x =
            ruler.left() + ruler.width() * (*marker / state.duration_sec.max(0.01)).clamp(0.0, 1.0);
        painter.line_segment(
            [Pos2::new(x, ruler.top()), Pos2::new(x, ruler.bottom())],
            Stroke::new(1.2, palette.marker),
        );
    }
    let response = ui.interact(
        ruler,
        ui.make_persistent_id("timeline-ruler"),
        Sense::click_and_drag(),
    );
    if response.clicked() || response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            state.playhead_sec =
                ((pointer.x - ruler.left()) / ruler.width()).clamp(0.0, 1.0) * state.duration_sec;
        }
    }
}

fn draw_layers(ui: &mut egui::Ui, state: &mut EditorState, area: Rect) {
    let palette = theme::palette();
    let body = Rect::from_min_max(Pos2::new(area.left(), area.top() + RULER_HEIGHT), area.max);
    ui.painter_at(body).rect_filled(body, 0.0, palette.canvas);
    let background = ui.interact(
        body,
        ui.make_persistent_id("timeline-empty-space"),
        Sense::click(),
    );
    if background.clicked() {
        state.selected_layer = None;
        state.inspector_open = false;
        state.tab = InspectorTab::LayerActions;
    }
    let layers = state.layers.clone();
    egui::ScrollArea::vertical()
        .id_salt("timeline-layer-list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(body.width());
            for layer in layers {
                let row = ui.allocate_ui(Vec2::new(body.width(), 25.0), |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        let selected = state.selected_layer.as_deref() == Some(layer.id.as_str());
                        let (eye_rect, eye_response) =
                            ui.allocate_exact_size(Vec2::new(58.0, 20.0), Sense::click());
                        let c = layer.kind.timeline_color();
                        ui.painter().rect_filled(
                            eye_rect,
                            10.0,
                            if selected {
                                palette.surface_hover
                            } else {
                                palette.surface
                            },
                        );
                        if selected {
                            ui.painter().rect_stroke(
                                eye_rect,
                                10.0,
                                Stroke::new(1.0, palette.accent),
                                egui::StrokeKind::Inside,
                            );
                        }
                        widgets::paint_icon(
                            ui.painter(),
                            Icon::Eye,
                            Rect::from_min_size(
                                Pos2::new(eye_rect.left() + 6.0, eye_rect.top() + 4.0),
                                Vec2::splat(12.0),
                            ),
                            if layer.visible {
                                palette.text_muted
                            } else {
                                Color32::from_gray(75)
                            },
                        );
                        let thumb = Rect::from_min_size(
                            Pos2::new(eye_rect.right() - 25.0, eye_rect.top() + 3.0),
                            Vec2::new(20.0, 14.0),
                        );
                        ui.painter().rect_filled(thumb, 3.0, c);
                        ui.painter().rect_stroke(
                            thumb,
                            3.0,
                            Stroke::new(1.0, Color32::from_white_alpha(55)),
                            egui::StrokeKind::Inside,
                        );
                        let eye_response = eye_response
                            .on_hover_text(format!("{} · toggle visibility", layer.name));
                        if eye_response.clicked() {
                            let before = state.snapshot();
                            state.record_snapshot(before);
                            state.selected_layer = Some(layer.id.clone());
                            state.inspector_open = true;
                            state.tab = InspectorTab::LayerActions;
                            let visible = if let Some(selected_layer) = state.selected_mut() {
                                selected_layer.visible = !selected_layer.visible;
                                selected_layer.visible
                            } else {
                                layer.visible
                            };
                            if let Some(track) = state
                                .project
                                .tracks
                                .iter_mut()
                                .find(|track| track.id == layer.id)
                            {
                                track.hidden = !visible;
                            }
                            state.dirty = true;
                        }
                        let lane_rect = Rect::from_min_max(
                            Pos2::new(area.left() + LABEL_WIDTH, ui.cursor().top()),
                            Pos2::new(body.right(), ui.cursor().top() + 22.0),
                        );
                        let lane_painter = ui.painter_at(lane_rect);
                        let start =
                            (layer.start_sec / state.duration_sec.max(0.01)).clamp(0.0, 1.0);
                        let end = (layer.end_sec / state.duration_sec.max(0.01)).clamp(start, 1.0);
                        let clip = Rect::from_min_max(
                            Pos2::new(
                                lane_rect.left() + start * lane_rect.width(),
                                lane_rect.top() + 2.0,
                            ),
                            Pos2::new(
                                (lane_rect.left() + end * lane_rect.width())
                                    .max(lane_rect.left() + start * lane_rect.width() + 3.0),
                                lane_rect.bottom() - 2.0,
                            ),
                        );
                        let alpha = if layer.visible { 255 } else { 70 };
                        let clip_color =
                            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha);
                        lane_painter.rect_filled(clip, 4.0, clip_color);
                        lane_painter.rect_stroke(
                            clip,
                            4.0,
                            Stroke::new(1.0, Color32::from_white_alpha(22)),
                            egui::StrokeKind::Inside,
                        );
                        let speed_suffix = if (layer.speed - 1.0).abs() > f32::EPSILON {
                            format!(" · {:.2}x", layer.speed)
                        } else {
                            String::new()
                        };
                        let mute_suffix = if layer.muted_audio { " · M" } else { "" };
                        ui.painter_at(clip).text(
                            clip.left_center() + Vec2::new(7.0, 0.0),
                            Align2::LEFT_CENTER,
                            format!("{}{speed_suffix}{mute_suffix}", layer.name),
                            egui::FontId::proportional(9.0),
                            palette.text,
                        );
                        let clip_response = ui.interact(
                            clip,
                            ui.make_persistent_id(("layer-clip", &layer.id)),
                            Sense::click_and_drag(),
                        );
                        if clip_response.clicked() {
                            state.selected_layer = Some(layer.id.clone());
                            state.inspector_open = true;
                            state.tab = InspectorTab::LayerActions;
                        }
                        if clip_response.drag_started() {
                            state.record_history();
                            state.timeline_drag_start =
                                Some((layer.id.clone(), layer.start_sec, layer.end_sec));
                            state.selected_layer = Some(layer.id.clone());
                            state.inspector_open = true;
                            state.tab = InspectorTab::LayerActions;
                        }
                        if clip_response.dragged() {
                            if let Some((dragged_id, start, end)) =
                                state.timeline_drag_start.as_ref()
                            {
                                let delta_sec = clip_response.drag_delta().x
                                    / lane_rect.width().max(1.0)
                                    * state.duration_sec;
                                if dragged_id == &layer.id {
                                    if let Some(active_layer) = state
                                        .layers
                                        .iter_mut()
                                        .find(|active_layer| active_layer.id == layer.id)
                                    {
                                        let duration = end - start;
                                        let new_start = (start + delta_sec)
                                            .clamp(0.0, (state.duration_sec - duration).max(0.0));
                                        active_layer.start_sec = new_start;
                                        active_layer.end_sec = new_start + duration;
                                        state.dirty = true;
                                    }
                                }
                            }
                        }
                        if clip_response.drag_stopped() {
                            state.timeline_drag_start = None;
                        }
                        clip_response.on_hover_text(format!(
                            "{:.2}s – {:.2}s • {:.2}s",
                            layer.start_sec,
                            layer.end_sec,
                            layer.end_sec - layer.start_sec
                        ));
                    });
                });
                let _ = row;
                ui.add_space(2.0);
            }
        });
}

fn draw_playhead(ui: &mut egui::Ui, state: &EditorState, area: Rect) {
    let palette = theme::palette();
    let ruler = ruler_rect(area);
    let body_top = area.top();
    let x = ruler.left() + ruler.width() * (state.playhead_sec / state.duration_sec.max(0.01));
    let clip = Rect::from_min_max(
        Pos2::new(ruler.left(), body_top),
        Pos2::new(ruler.right(), area.bottom()),
    );
    let painter = ui.painter_at(clip);
    painter.line_segment(
        [Pos2::new(x, body_top), Pos2::new(x, area.bottom())],
        Stroke::new(1.5, Color32::WHITE),
    );
    let badge = Rect::from_center_size(
        Pos2::new(x, body_top + RULER_HEIGHT + 8.0),
        Vec2::new(70.0, 18.0),
    );
    painter.rect_filled(badge, 5.0, palette.surface);
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        state.timecode(),
        egui::FontId::monospace(10.0),
        palette.text,
    );
}

fn draw_footer(ui: &mut egui::Ui, state: &mut EditorState, panel: Rect) {
    let palette = theme::palette();
    let footer = Rect::from_min_max(
        Pos2::new(panel.left(), panel.bottom() - FOOTER_HEIGHT),
        panel.max,
    );
    ui.painter_at(footer)
        .rect_filled(footer, 0.0, palette.panel);
    ui.painter().line_segment(
        [footer.left_top(), footer.right_top()],
        Stroke::new(1.0, palette.border),
    );
    let mobile = ui
        .ctx()
        .input(|input| input.content_rect().width() <= 600.0);
    ui.scope_builder(egui::UiBuilder::new().max_rect(footer), |ui| {
        if mobile {
            egui::ScrollArea::horizontal()
                .id_salt("timeline-mobile-footer")
                .auto_shrink([false, true])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        let can_undo = !state.undo_stack.is_empty();
                        if ui
                            .add_enabled_ui(can_undo, |ui| {
                                widgets::icon_button(
                                    ui,
                                    Icon::Undo,
                                    false,
                                    if can_undo { "Undo" } else { "Nothing to undo" },
                                )
                            })
                            .inner
                            .clicked()
                        {
                            state.undo();
                        }
                        let can_redo = !state.redo_stack.is_empty();
                        if ui
                            .add_enabled_ui(can_redo, |ui| {
                                widgets::icon_button(
                                    ui,
                                    Icon::Redo,
                                    false,
                                    if can_redo { "Redo" } else { "Nothing to redo" },
                                )
                            })
                            .inner
                            .clicked()
                        {
                            state.redo();
                        }
                        for (action, icon, label) in [
                            ("trim_start", Icon::TrimLeft, "Trim start at playhead"),
                            ("split", Icon::Split, "Split at playhead"),
                            ("trim_end", Icon::TrimRight, "Trim end at playhead"),
                        ] {
                            if widgets::icon_button(ui, icon, false, label).clicked() {
                                match action {
                                    "trim_start" => state.trim_selected_to_playhead(true),
                                    "split" => state.split_at_playhead(),
                                    "trim_end" => state.trim_selected_to_playhead(false),
                                    _ => {}
                                }
                            }
                        }
                        if widgets::icon_button(
                            ui,
                            Icon::Duplicate,
                            false,
                            "Duplicate selected layer",
                        )
                        .clicked()
                        {
                            state.duplicate_selected();
                        }
                        if widgets::icon_button(ui, Icon::Delete, false, "Delete selected layer")
                            .clicked()
                        {
                            state.delete_selected();
                        }
                        ui.add_space(8.0);
                    });
                });
            return;
        }
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            let can_undo = !state.undo_stack.is_empty();
            if ui
                .add_enabled_ui(can_undo, |ui| {
                    widgets::icon_button(
                        ui,
                        Icon::Undo,
                        false,
                        if can_undo { "Undo" } else { "Nothing to undo" },
                    )
                })
                .inner
                .clicked()
            {
                state.undo();
            }
            let can_redo = !state.redo_stack.is_empty();
            if ui
                .add_enabled_ui(can_redo, |ui| {
                    widgets::icon_button(
                        ui,
                        Icon::Redo,
                        false,
                        if can_redo { "Redo" } else { "Nothing to redo" },
                    )
                })
                .inner
                .clicked()
            {
                state.redo();
            }
            ui.with_layout(
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| {
                    ui.horizontal(|ui| {
                        for (action, icon, label) in [
                            ("trim_start", Icon::TrimLeft, "Trim start at playhead"),
                            ("split", Icon::Split, "Split at playhead"),
                            ("trim_end", Icon::TrimRight, "Trim end at playhead"),
                        ] {
                            if widgets::icon_button(ui, icon, false, label).clicked() {
                                match action {
                                    "trim_start" => state.trim_selected_to_playhead(true),
                                    "split" => state.split_at_playhead(),
                                    "trim_end" => state.trim_selected_to_playhead(false),
                                    _ => {}
                                }
                            }
                        }
                    });
                },
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                if widgets::icon_button(ui, Icon::Delete, false, "Delete selected layer").clicked()
                {
                    state.delete_selected();
                }
                if widgets::icon_button(ui, Icon::Duplicate, false, "Duplicate selected layer")
                    .clicked()
                {
                    state.duplicate_selected();
                }
            });
        });
    });
}
