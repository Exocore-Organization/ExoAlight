use crate::state::timing::Edge;
use crate::state::{EditorState, FillMode, GroupMode, InspectorTab, LayerKind, MultiTimingAction};
use crate::theme;
use crate::widgets::{self, Icon};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};

const RULER_HEIGHT: f32 = 22.0;
const TRANSPORT_HEIGHT: f32 = 38.0;
const FOOTER_HEIGHT: f32 = 44.0;
const ROW_HOLD_SECONDS: f64 = 0.4;
pub(crate) const ROW_STRIDE: f32 = 27.;

/// Egui owns the pointer from press to release. Accumulate pixels from the
/// original press so slow drags don't lose fractional frames on each update.
pub(crate) fn scrub_ruler(
    ui: &mut egui::Ui,
    s: &mut EditorState,
    r: &egui::Response,
    badge: Rect,
    rate: f32,
    dismiss: bool,
) {
    if s.timeline_drag_start.is_some() || s.holding_track() {
        return;
    }
    let hit = r.interact_pointer_pos().is_some_and(|p| badge.contains(p));
    // A tap on the timecode marks the current frame, even near its edges.
    // The ruler retains the pointer when a press turns into a scrub.
    if hit && r.clicked() {
        // Tapping the timecode badge marks the playhead frame; it must not
        // toggle an existing marker at that frame off.
        if !s.has_marker_at_playhead() {
            s.add_marker();
        }
        return;
    }
    let menu = !hit && (r.secondary_clicked() || r.long_touched());
    egui::Popup::from_response(r)
        .at_position(badge.center_bottom())
        .open_memory(menu.then_some(egui::SetOpenCommand::Toggle))
        .show(|ui| {
            ui.set_max_width((ui.ctx().content_rect().width() - 32.).clamp(160., 260.));
            ui.horizontal(|ui| {
                for (label, step) in [("‹ 1 frame", -1), ("1 frame ›", 1)] {
                    if ui.button(label).clicked() {
                        s.seek_frame(s.frame(s.playhead_sec) + step);
                    }
                }
            });
            ui.checkbox(&mut s.snapping, "Snap to playhead, markers and edges");
            ui.add(egui::Slider::new(&mut s.snap_pixels, 1.0..=12.0).suffix(" px"));
            if s.selected().is_some() && !s.is_multi() {
                ui.separator();
                for (label, start, moving) in [
                    ("Trim start to playhead", true, false),
                    ("Trim end to playhead", false, false),
                    ("Move start to playhead", true, true),
                    ("Move end to playhead", false, true),
                ] {
                    if ui.button(label).clicked() {
                        s.align_to_playhead(start, moving);
                        ui.close();
                    }
                }
            }
        });
    if r.clicked() && !dismiss && !menu {
        if let Some(pos) = r.interact_pointer_pos() {
            seek_pixels(
                ui,
                s,
                s.frame(s.playhead_sec),
                pos.x - badge.center().x,
                rate,
            );
        }
    } else {
        scrub_drag(ui, s, r, rate, true);
    }
}

fn seek_pixels(ui: &egui::Ui, s: &mut EditorState, frame: i64, dx: f32, rate: f32) {
    s.seek_frame(frame + (dx * s.fps() / rate).round() as i64);
    ui.ctx().request_repaint();
}

// Keep the rendered timeline under the finger between frame boundaries. Only
// the rounded frame reaches the composition, timecode and project snapshot.
#[derive(Clone, Copy)]
struct Scrub {
    press: Pos2,
    frame: i64,
    active: bool,
}

fn scrub_drag(ui: &egui::Ui, s: &mut EditorState, r: &egui::Response, rate: f32, ruler: bool) {
    let id = r.id.with("frame-anchor");
    let (pressed, down, released) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.primary_released(),
        )
    });
    if pressed {
        ui.data_mut(|d| d.remove::<Scrub>(id));
        if r.is_pointer_button_down_on() {
            if let Some(press) = ui.input(|i| i.pointer.press_origin()) {
                ui.data_mut(|d| {
                    d.insert_temp(
                        id,
                        Scrub {
                            press,
                            frame: s.frame(s.playhead_sec),
                            active: false,
                        },
                    )
                });
            }
        }
    }
    let Some(mut anchor) = ui.data(|d| d.get_temp::<Scrub>(id)) else {
        return;
    };
    // Touch backends can deliver a final move, release and PointerGone in
    // one pass. The release coordinates are authoritative in that case.
    let (cancel, pos) = ui.input(|i| {
        let end = released
            .then(|| {
                i.events.iter().rev().find_map(|e| match e {
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => Some(*pos),
                    _ => None,
                })
            })
            .flatten();
        (
            gesture_canceled(i),
            end.or_else(|| i.pointer.interact_pos()),
        )
    });
    if !down || cancel {
        ui.data_mut(|d| d.remove::<Scrub>(id));
    }
    let Some(pos) = pos.filter(|_| !cancel) else {
        return;
    };
    let delta = pos - anchor.press;
    if !anchor.active {
        if !(r.dragged() || r.drag_stopped() || (released && delta.length() > 6.)) {
            return;
        }
        if !ruler && delta.y.abs() > delta.x.abs() {
            ui.data_mut(|d| d.remove::<Scrub>(id));
            return;
        }
        anchor.active = true;
        if down {
            ui.data_mut(|d| d.insert_temp(id, anchor));
        }
    }
    let fps = f64::from(s.fps());
    let frame = (anchor.frame as f64 - f64::from(delta.x) * fps / f64::from(rate))
        .clamp(0., f64::from(s.duration_sec) * fps);
    s.seek_frame(frame.round() as i64);
    s.timeline_offset_sec = if down {
        (frame / fps) as f32 - s.playhead_sec
    } else {
        0.
    };
}

pub(crate) fn origin(state: &EditorState, center: f32, rate: f32) -> f32 {
    center - (state.playhead_sec + state.timeline_offset_sec) * rate
}

// Only emit ticks in the visible range of the composition. Spare project
// duration remains seekable, even past the last clip in the current group.
pub(crate) fn draw_ticks(
    paint: &egui::Painter,
    ruler: Rect,
    start: f32,
    rate: f32,
    state: &EditorState,
) {
    let fps = state.fps().max(1.);
    let second = fps.round() as i64;
    let half = (second / 2).max(1);
    let px = rate / fps;
    let stride = (2.7 / px).ceil().max(1.) as i64;
    let first = (((ruler.left() - start) / px).ceil() as i64).max(0);
    let end = state
        .active_layers()
        .iter()
        .map(|layer| layer.end_sec)
        .reduce(f32::max)
        .unwrap_or(state.duration_sec)
        .min(state.duration_sec);
    let last = (((ruler.right() - start) / px).floor() as i64).min(state.frame(end));
    let color = theme::palette().text_muted;
    for frame in first..=last {
        let height = if frame % second == 0 {
            17.
        } else if frame % second == half {
            11.
        } else if frame % stride == 0 {
            5.
        } else {
            continue;
        };
        paint.vline(
            start + frame as f32 * px,
            ruler.top()..=ruler.top() + height,
            Stroke::new(0.8, color.gamma_multiply(0.54)),
        );
    }
}

fn vertical(r: &egui::Response) -> bool {
    let delta = r.total_drag_delta().unwrap_or_default();
    delta.y.abs() > delta.x.abs()
}

// Register underneath all row controls, before calculating tick and clip positions.
pub(crate) fn track_surface(
    ui: &mut egui::Ui,
    s: &mut EditorState,
    rect: Rect,
    rate: f32,
) -> egui::Response {
    let r = ui.interact(
        rect,
        ui.scope_id().with("track-surface"),
        Sense::click_and_drag(),
    );
    if s.timeline_drag_start.is_none() && !s.holding_track() {
        scrub_drag(ui, s, &r, rate, false);
    }
    r
}

fn gesture_canceled(i: &egui::InputState) -> bool {
    !i.focused
        || i.key_pressed(egui::Key::Escape)
        || i.multi_touch().is_some()
        || i.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::Touch {
                    phase: egui::TouchPhase::Cancel,
                    ..
                }
            )
        })
        || (!i.pointer.primary_down() && !i.pointer.primary_released())
        || (i.pointer.primary_down() && !i.pointer.has_pointer())
}

pub(crate) fn update_drag(ctx: &egui::Context, s: &mut EditorState) {
    if !s.playing {
        s.timeline_offset_sec = 0.;
    }
    let Some(drag) = &s.timeline_drag_start else {
        return;
    };
    let (cancel, down, pos, snap) = ctx.input(|i| {
        (
            gesture_canceled(i),
            i.pointer.primary_down(),
            i.pointer.interact_pos(),
            !i.modifiers.alt,
        )
    });
    if let Some(pos) = pos.filter(|_| !cancel) {
        let delta = ((pos.x - drag.anchor) * s.fps() / drag.rate).round() as i64;
        s.adjust_clip(delta, snap);
    }
    if cancel || !down {
        s.finish_clip_drag(cancel);
        ctx.request_repaint();
    } else if ctx.input(|i| i.pointer.delta() != Vec2::ZERO) {
        ctx.request_repaint();
    }
}

pub(crate) fn timing_readout(ui: &egui::Ui, s: &EditorState, bar: Rect) {
    let Some(drag) = &s.timeline_drag_start else {
        return;
    };
    let p = theme::palette();
    let paint = ui.painter_at(bar);
    paint.rect_filled(bar, 0., p.panel);
    let width = bar.width().min(600.) / 3.;
    let size = (width / 15.5).clamp(8., 12.);
    for (i, (label, value)) in ["Start", "End", "Duration", "In", "Out", "Change"]
        .into_iter()
        .zip(drag.readout(s))
        .enumerate()
    {
        let x = bar.center().x + ((i % 3) as f32 - 1.) * width;
        let y = bar.center().y
            + if i < 3 {
                -bar.height() / 4.
            } else {
                bar.height() / 4.
            };
        let r = Rect::from_center_size(Pos2::new(x, y), Vec2::new(width - 4., bar.height() / 2.));
        paint.text(
            r.left_center(),
            Align2::LEFT_CENTER,
            label,
            theme::font_semibold(size.min(width / 17.)),
            p.text_muted,
        );
        paint.text(
            r.right_center(),
            Align2::RIGHT_CENTER,
            value,
            theme::font_mono_semibold(size),
            if i == 5 { p.mint } else { p.text },
        );
    }
}

pub fn draw(ui: &mut egui::Ui, state: &mut EditorState) {
    update_drag(ui.ctx(), state);
    let palette = theme::palette();
    let panel = ui.available_rect_before_wrap();
    ui.set_min_height(panel.height());
    let painter = ui.painter_at(panel);
    painter.rect_filled(panel, 0.0, palette.panel);

    let screen_width = ui.ctx().input(|input| input.content_rect().width());
    let mobile = panel.width() < 394.0;
    let narrow = screen_width <= 900.0 || panel.width() < 500.0;
    let transport_height = if mobile { 64.0 } else { TRANSPORT_HEIGHT };
    let left_column = if narrow { 80.0 } else { 120.0 };
    let right_column = if narrow { 124.0 } else { 150.0 };
    let center_left = panel.left() + 12.0 + left_column;
    let center_right = panel.right() - 12.0 - right_column;
    let center_width = (center_right - center_left).max(0.0);
    let button_size = if mobile { 32.0 } else { 28.0 };
    let button_gap = if mobile {
        4.0
    } else {
        ((center_width - 112.0) / 3.0).clamp(0.0, 14.0)
    };
    let controls_width = button_size * 6.0 + button_gap * 5.0;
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
    if widgets::transport_button(ui, control_rect(0.0), Icon::Next(false), 15.0, false, "Prev keyframe / marker").clicked()
    {
        state.goto_prev_key_or_marker();
    }
    if widgets::transport_button(ui, control_rect(1.0), Icon::Start, 15.0, false, "Start").clicked()
    {
        state.seek(0.0);
    }
    if widgets::transport_button(
        ui,
        control_rect(2.0),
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
    if widgets::transport_button(ui, control_rect(3.0), Icon::End, 15.0, false, "End").clicked() {
        state.seek(state.duration_sec);
    }
    if widgets::transport_button(ui, control_rect(4.0), Icon::Next(true), 15.0, false, "Next keyframe / marker").clicked()
    {
        state.goto_next_key_or_marker();
    }
    if widgets::transport_button(
        ui,
        control_rect(5.0),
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
            panel.right() - 50.0,
            if mobile {
                panel.top() + 4.0
            } else {
                transport_center_y - 12.0
            },
        ),
        Vec2::new(42.0, 24.0),
    );
    let add_response = ui.interact(
        add_rect,
        ui.make_persistent_id("transport-add-layer"),
        Sense::click(),
    );
    ui.painter().rect_filled(
        add_rect,
        12.0,
        palette
            .accent
            .gamma_multiply(if add_response.hovered() { 0.22 } else { 0.12 }),
    );
    ui.painter().rect_stroke(
        add_rect,
        12.0,
        Stroke::new(1.0, palette.accent),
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
        state.multi_select_mode = false;
        state.selected_ids.truncate(1);
        state.selected_layer = state.selected_ids.first().cloned();
        state.tab = if state.tab == InspectorTab::Add && state.inspector_open {
            InspectorTab::LayerActions
        } else {
            InspectorTab::Add
        };
        state.inspector_open = true;
    }
    let mut check = Rect::from_center_size(
        Pos2::new(add_rect.left() - 16.0, transport_center_y),
        Vec2::new(28.0, 26.0),
    );
    if state.is_multi() {
        painter.rect_filled(check, 5.0, palette.accent_soft);
    }
    if widgets::transport_button(
        ui,
        check,
        Icon::Multi,
        17.0,
        state.is_multi(),
        "Multi-Select",
    )
    .clicked()
    {
        if state.is_multi() {
            state.multi_select_mode = false;
            state.select_layer(state.selected_layer.clone());
        } else {
            state.multi_select_mode = true;
        }
        state.ms_align_open = false;
    }
    check = check.translate(Vec2::new(-36.0, 0.0));
    if widgets::transport_button(ui, check, Icon::Loop, 16.0, state.looping, "Loop").clicked() {
        state.looping = !state.looping;
    }
    let left = panel.left() + if panel.width() < 500.0 { 66.0 } else { 74.0 };
    let area = Rect::from_min_max(
        Pos2::new(panel.left(), panel.top() + transport_height),
        Pos2::new(panel.right(), panel.bottom() - FOOTER_HEIGHT),
    );
    let ruler = Rect::from_min_max(
        Pos2::new(left, area.top()),
        Pos2::new(
            (panel.right() - 22.0).max(left + 1.0),
            area.top() + RULER_HEIGHT,
        ),
    );
    painter.rect_filled(area, 0.0, palette.tracks);
    painter.rect_filled(
        Rect::from_min_max(area.min, Pos2::new(area.right(), ruler.bottom())),
        0.0,
        palette.panel_alt,
    );
    let play_x = panel.center().x;
    let rate = (ruler.width() / 9.).clamp(40., 140.);
    let badge = Rect::from_center_size(
        Pos2::new(play_x.min(panel.right() - 34.0), ruler.top() + 16.0),
        Vec2::new(62.0, 17.0),
    );
    let surface = track_surface(
        ui,
        state,
        Rect::from_min_max(Pos2::new(area.left(), ruler.bottom()), area.max),
        rate,
    );
    let scrub = ui.interact(
        ruler.union(badge),
        ui.make_persistent_id("ruler-scrub"),
        Sense::click_and_drag(),
    );
    scrub_ruler(ui, state, &scrub, badge, rate, false);
    let start = origin(state, play_x, rate);
    draw_ticks(&painter, ruler, start, rate, state);
    let x_at = |time: f32| start + time * rate;
    for &time in &state.markers {
        let x = x_at(time);
        if !ruler.x_range().contains(x) {
            continue;
        }
        painter.vline(
            x,
            area.y_range(),
            Stroke::new(1.0, palette.marker.gamma_multiply(0.5)),
        );
        painter.circle_filled(Pos2::new(x, ruler.top() + 6.0), 3.5, palette.marker);
    }
    let body = Rect::from_min_max(Pos2::new(area.left(), ruler.bottom() + 4.0), area.max);
    draw_layers(ui, state, body, ruler, Some((start, rate)), &surface);
    let playhead_color = if state.has_marker_at_playhead() {
        palette.marker
    } else {
        palette.text
    };
    painter.vline(play_x, area.y_range(), Stroke::new(1.5, playhead_color));
    painter.rect_filled(badge.translate(Vec2::new(0., 2.)), 5., palette.shadow_color);
    painter.rect_filled(badge, 5.0, palette.surface);
    painter.rect_stroke(
        badge,
        5.,
        Stroke::new(1., palette.text.gamma_multiply(0.16)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        state.timecode(),
        theme::font_mono_semibold(10.0),
        palette.text,
    );
    ui.painter().text(
        Pos2::new(panel.left() + 12.0, transport_center_y),
        Align2::LEFT_CENTER,
        state.timecode(),
        egui::FontId::monospace(if mobile { 10.0 } else { 12.0 }),
        palette.text_muted,
    );

    timing_readout(
        ui,
        state,
        Rect::from_min_size(panel.min, Vec2::new(panel.width(), transport_height)),
    );
    draw_footer(ui, state, panel);
}

pub fn layer_menu(response: &egui::Response, state: &mut EditorState) {
    let screen = response.ctx.content_rect();
    let phone = crate::mobile::stacked(screen.size());
    let mut popup = egui::Popup::menu(response);
    if phone {
        popup = popup
            .align(egui::RectAlign::BOTTOM_END)
            .align_alternatives(&[]);
    }
    popup.show(|ui| {
        if phone {
            ui.spacing_mut().item_spacing.y = 1.;
            let space = (screen.bottom() - response.rect.bottom() - 16.).max(130.);
            let row_height = ((space - 18.) / 8.).floor().clamp(22., 27.);
            egui::ScrollArea::vertical()
                .max_height(space)
                .auto_shrink([true, true])
                .show(ui, |ui| layer_actions(ui, state, row_height));
        } else {
            layer_actions(ui, state, 27.);
        }
    });
}

fn layer_actions(ui: &mut egui::Ui, state: &mut EditorState, row_height: f32) {
    let n = state.selected_ids.len();
    ui.set_min_width(204.0);
    if n == 1 && state.selected().is_some_and(|l| l.is_group) {
        if ui.button("Edit Group").clicked() {
            state.enter_selected_group();
            ui.close();
            return;
        }
        if ui.button("Ungroup").clicked() {
            state.ungroup_selected();
            ui.close();
            return;
        }
        ui.separator();
    }
    let layers = match n {
        0 => "Layer".to_owned(),
        1 => "1 Layer".to_owned(),
        _ => format!("{n} Layers"),
    };
    for (i, (label, enabled)) in [
        (
            "Select All Layers".to_owned(),
            !state.active_layers().is_empty(),
        ),
        (format!("Duplicate {layers}"), n > 0),
        ("Save Preset".into(), n > 0),
        (format!("Copy {layers}"), n > 0),
        ("Paste Layer".into(), !state.clipboard.is_empty()),
        ("Paste Style".into(), !state.clipboard.is_empty() && n > 0),
        ("Delete Selected".into(), n > 0),
        ("Deselect Layer".into(), n > 0),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 6 {
            ui.separator();
        }
        let txt = egui::RichText::new(label).size(12.0).color(if i == 6 {
            theme::palette().danger
        } else {
            theme::palette().text
        });
        let r = ui.add_enabled(
            enabled,
            egui::Button::new(txt)
                .frame(false)
                .min_size(Vec2::new(204.0, row_height)),
        );
        if i == 1 {
            widgets::paint_icon(
                ui.painter(),
                Icon::Duplicate,
                Rect::from_center_size(
                    r.rect.right_center() - Vec2::new(19.0, 0.0),
                    Vec2::splat(14.0),
                ),
                theme::palette().text_muted,
            );
        }
        if i == 2 {
            widgets::badge(
                ui.painter(),
                r.rect.right_center() - Vec2::new(20.0, 0.0),
                "NEW",
            );
        }
        if r.clicked() {
            match i {
                0 => {
                    state.selected_ids =
                        state.active_layers().iter().map(|l| l.id.clone()).collect();
                    state.selected_layer = state.selected_ids.last().cloned();
                    state.multi_select_mode = true;
                    state.ms_align_open = false;
                }
                1 => state.duplicate_selected_layers(),
                2 => state.save_selected_preset(),
                3 => state.copy_selected_layers(),
                4 => state.paste_selected_layers(),
                5 => state.paste_style_to_selected(),
                6 => state.delete_selected_layers(),
                _ => {
                    state.select_layer(None);
                    state.multi_select_mode = false;
                    state.ms_align_open = false;
                }
            }
            ui.close();
        }
    }
}

enum RowAction {
    Pick,
    Seek(f32),
    ShiftKeys(i64),
    Visibility,
    Edit,
    Drag(Edge),
    Reorder,
    Sweep,
}

fn row_hold(response: &egui::Response) -> bool {
    if response.long_touched() {
        return true;
    }
    // Moving before the hold expires cancels the gesture for this press.
    if !response.is_pointer_button_down_on() || (response.dragged() && !response.drag_started()) {
        return false;
    }
    let held = response.ctx.input(|i| {
        i.pointer
            .press_start_time()
            .filter(|_| i.pointer.primary_down())
            .map(|start| i.time - start)
    });
    let Some(held) = held else { return false };
    if held >= ROW_HOLD_SECONDS {
        return true;
    }
    if !response.dragged() {
        response
            .ctx
            .request_repaint_after(std::time::Duration::from_secs_f64(ROW_HOLD_SECONDS - held));
    }
    false
}

fn paint_grip(p: &egui::Painter, r: Rect, color: Color32) {
    let c = r.center();
    for y in [-3., 0., 3.] {
        p.hline(c.x - 4. ..=c.x + 4., c.y + y, Stroke::new(1., color));
    }
}

pub(crate) fn draw_layers(
    ui: &mut egui::Ui,
    state: &mut EditorState,
    body: Rect,
    ruler: Rect,
    scroll: Option<(f32, f32)>,
    surface: &egui::Response,
) {
    let p = theme::palette();
    let mut event = None;
    let mut drop_target = None;
    let stacked = crate::mobile::stacked(ui.ctx().content_rect().size());
    let background_tapped = surface.clicked() && crate::mobile::can_dismiss_panel(ui, state);
    let count = state.active_layers().len();
    let pointer = ui.input(|i| i.pointer.interact_pos());
    // Keep IDs stable when a hold temporarily renders rows outside the ScrollArea.
    let track_id = ui.make_persistent_id("track");
    let mut origin = body.top();
    let drag_origin = ui.make_persistent_id("held-track-origin");
    let holding = state.holding_track();
    let from = state.timeline_reorder_drag.as_ref().and_then(|id| {
        state
            .active_layers()
            .iter()
            .position(|layer| &layer.id == id)
    });
    let target_at = |top: f32| {
        pointer
            .filter(|p| body.contains(*p) && count > 0)
            .map(|p| (((p.y - top) / ROW_STRIDE).floor() as usize).min(count - 1))
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
        ui.set_clip_rect(body.intersect(ui.clip_rect()));
        ui.spacing_mut().item_spacing.y = 3.0;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("tracks")
            // A docked phone timeline can have only 30 points below the ruler.
            .min_scrolled_height(0.)
            .animated(scroll.is_none())
            .auto_shrink([false, false])
            .scroll_source(
                egui::scroll_area::ScrollSource::SCROLL_BAR
                    | egui::scroll_area::ScrollSource::MOUSE_WHEEL,
            );
        // Carry edge autoscroll back into the ordinary virtualized list.
        let resume = drag_origin.with("resume");
        if !holding {
            if let Some(offset) = ui.data_mut(|d| d.remove_temp::<f32>(resume)) {
                area = area.vertical_scroll_offset(offset).animated(false);
            }
        }
        let key = ui.make_persistent_id("focus-track");
        let focus = state
            .selected_layer
            .as_ref()
            .filter(|_| !state.is_multi())
            .and_then(|id| {
                state
                    .active_layers()
                    .iter()
                    .position(|l| &l.id == id)
                    .map(|index| (id.clone(), body.height(), index))
            });
        let previous = ui.data_mut(|data| {
            std::mem::replace(
                data.get_temp_mut_or_default::<Option<(String, f32, usize)>>(key),
                focus.clone(),
            )
        });
        let reveal = focus
            .filter(|f| previous.as_ref() != Some(f))
            .map(|(_, _, index)| index);
        if reveal.is_some() {
            area = area.animated(false);
        }
        // Rows capture horizontal clip drags and long presses before the
        // scroll area sees them. Keep a vertical swipe until release, even
        // if virtualization removes the row where the gesture started.
        let swipe_id = ui.make_persistent_id("track-swipe");
        let mut begin_swipe = surface.drag_started() && vertical(surface);
        // Keep the same screen-space row origin while the phone dock expands.
        // Letting ScrollArea re-center or clamp here moves the row out from under the finger.
        let held_origin = if holding {
            let mut top = ui
                .data(|d| d.get_temp::<f32>(drag_origin))
                .unwrap_or(body.top());
            if let Some(pos) = pointer.filter(|p| body.contains(*p)) {
                let (moving, dt) = ui.input(|i| {
                    (
                        i.pointer.primary_down()
                            && i.pointer
                                .press_origin()
                                .is_some_and(|start| (start.y - pos.y).abs() > 8.),
                        i.stable_dt.min(0.05),
                    )
                });
                if moving {
                    let speed = 210. * dt;
                    let bottom = top + count as f32 * ROW_STRIDE - 3.;
                    let edge = (body.height() * 0.2).min(18.);
                    if pos.y < body.top() + edge && top < body.top() {
                        top = (top + speed).min(body.top());
                        ui.ctx().request_repaint();
                    } else if pos.y > body.bottom() - edge && bottom > body.bottom() {
                        top -= speed.min(bottom - body.bottom());
                        ui.ctx().request_repaint();
                    }
                }
            }
            Some(top)
        } else {
            None
        };
        let mut rows = |ui: &mut egui::Ui, range: std::ops::Range<usize>| {
            origin =
                held_origin.unwrap_or_else(|| ui.cursor().top() - range.start as f32 * ROW_STRIDE);
            // Resolve the target after layout. An initial offset can be clamped
            // against the previous viewport when rotating to a shorter timeline.
            if let Some(index) = reveal.filter(|_| !holding) {
                let center = Pos2::new(body.center().x, origin + index as f32 * ROW_STRIDE + 12.);
                ui.scroll_to_rect(
                    Rect::from_center_size(center, Vec2::splat(24.)),
                    Some(egui::Align::Center),
                );
            }
            if !holding && row_hold(surface) {
                if let Some(pos) = ui
                    .input(|i| i.pointer.press_origin())
                    .filter(|p| body.contains(*p) && ruler.x_range().contains(p.x) && p.y >= origin)
                {
                    let index = ((pos.y - origin) / ROW_STRIDE).floor() as usize;
                    if index < count {
                        event = Some((index, RowAction::Reorder));
                    }
                }
            }
            // Preview the insertion without mutating project order or recording
            // history until release. Only visible rows need the permutation.
            drop_target = target_at(origin);
            let layers = state.active_layers();
            for index in range {
                let source = match from.zip(drop_target) {
                    Some((a, b)) if index == b => a,
                    Some((a, b)) if a <= index && index < b => index + 1,
                    Some((a, b)) if b < index && index <= a => index - 1,
                    _ => index,
                };
                let Some(layer) = layers.get(source) else {
                    continue;
                };
                let row = Rect::from_min_size(
                    Pos2::new(body.left(), origin + index as f32 * ROW_STRIDE),
                    Vec2::new(body.width(), 24.0),
                );
                let cy = row.center().y;
                let id = track_id.with(&layer.id);
                let selected = state.selected_ids.contains(&layer.id);
                let pill = Rect::from_min_max(
                    Pos2::new(
                        if stacked {
                            row.left() - 9.
                        } else {
                            row.left() + 8.
                        },
                        cy - if stacked { 12. } else { 10. },
                    ),
                    Pos2::new(
                        if stacked {
                            ruler.left()
                        } else {
                            ruler.left() - 6.
                        },
                        cy + if stacked { 12. } else { 10. },
                    ),
                );
                let eye = Rect::from_center_size(
                    pill.left_center() + Vec2::new(if stacked { 26. } else { 14. }, 0.0),
                    Vec2::new(26.0, 20.0),
                );
                let paint = ui.painter_at(row);
                if from.is_some() && drop_target == Some(index) {
                    paint.rect_filled(row, 3.0, p.accent_soft);
                    paint.rect_stroke(row, 3.0, Stroke::new(1.0, p.mint), egui::StrokeKind::Inside);
                }
                let checked = state.is_multi() && selected;
                paint.rect_filled(pill, 10.0, if checked { p.mint } else { p.surface });
                if checked {
                    paint.circle_filled(eye.center(), 7.0, p.ink);
                    let c = eye.center();
                    paint.add(egui::Shape::line(
                        vec![
                            c + Vec2::new(-3.5, 0.0),
                            c + Vec2::new(-1.0, 2.5),
                            c + Vec2::new(3.5, -2.5),
                        ],
                        Stroke::new(1.6, p.mint),
                    ));
                    paint.text(
                        pill.right_center() - Vec2::new(6.0, 0.0),
                        Align2::RIGHT_CENTER,
                        layer.name.chars().take(4).collect::<String>(),
                        theme::font_bold(9.0),
                        p.ink,
                    );
                } else {
                    widgets::paint_icon(
                        &paint,
                        Icon::Eye,
                        eye.shrink2(if stacked {
                            Vec2::new(3., 1.)
                        } else {
                            Vec2::new(8.0, 4.0)
                        }),
                        if layer.visible {
                            p.text_muted
                        } else {
                            p.text_dim
                        },
                    );
                    if !layer.visible {
                        paint.line_segment(
                            [
                                eye.center() - Vec2::splat(6.0),
                                eye.center() + Vec2::splat(6.0),
                            ],
                            Stroke::new(1.4, p.text_muted),
                        );
                    }
                    let thumb = Rect::from_center_size(
                        pill.right_center() - Vec2::new(if stacked { 18. } else { 16. }, 0.0),
                        if stacked {
                            Vec2::splat(16.)
                        } else {
                            Vec2::new(18.0, 14.0)
                        },
                    );
                    if let Some((texture, _)) = state.image_previews.get(&layer.id) {
                        paint.image(
                            texture.id(),
                            thumb,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else if let Some(path) = &layer.vector {
                        let mut paths = path.outlines(thumb.size());
                        for point in paths.iter_mut().flatten() {
                            *point += thumb.center().to_vec2();
                        }
                        let mut mesh = egui::Mesh::default();
                        crate::shapes::strips(paths.iter().map(Vec::as_slice), |quad| {
                            let i = mesh.vertices.len() as u32;
                            for pt in quad {
                                mesh.colored_vertex(pt, layer.color32());
                            }
                            mesh.add_triangle(i, i + 1, i + 2);
                            mesh.add_triangle(i, i + 2, i + 3);
                        });
                        if !mesh.indices.is_empty() {
                            ui.painter_at(thumb).add(egui::Shape::mesh(mesh));
                        }
                    } else if crate::audio::is_audio(layer) {
                        widgets::paint_icon(&paint, Icon::Music, thumb, p.text);
                    } else if layer.is_group
                        || matches!(layer.kind, LayerKind::Camera | LayerKind::Null)
                    {
                        widgets::paint_icon(
                            &paint,
                            if layer.is_group {
                                Icon::GroupBox(layer.group_mode)
                            } else if layer.kind == LayerKind::Null {
                                Icon::Null
                            } else {
                                Icon::Camera
                            },
                            thumb,
                            p.text_muted,
                        );
                    } else {
                        paint.rect_filled(
                            thumb,
                            if layer.shape == "Circle" { 7.0 } else { 2.0 },
                            layer.color32(),
                        );
                    }
                }
                let tag = ui
                    .interact(pill, id.with("tag"), Sense::click_and_drag())
                    .on_hover_text("Tap the eye for visibility. Hold and swipe to select layers.");
                if !holding {
                    if row_hold(&tag) {
                        event = Some((index, RowAction::Sweep));
                    } else if tag.drag_started() {
                        begin_swipe = true;
                    } else if tag.clicked() {
                        let visibility = !state.is_multi()
                            && tag.interact_pointer_pos().is_some_and(|p| eye.contains(p));
                        event = Some((
                            index,
                            if visibility {
                                RowAction::Visibility
                            } else {
                                RowAction::Pick
                            },
                        ));
                    }
                } else if state.timeline_reorder_drag.as_ref() == Some(&layer.id) {
                    paint.rect_stroke(
                        pill,
                        10.0,
                        Stroke::new(1.5, p.mint),
                        egui::StrokeKind::Inside,
                    );
                }
                let x = |t: f32| {
                    if let Some((start, rate)) = scroll {
                        return start + t * rate;
                    }
                    ruler.left()
                        + ruler.width() * (t / state.duration_sec.max(0.001)).clamp(0.0, 1.0)
                };
                // Keep the true clip origin for everything that travels with
                // the layer. Clip only painting and pointer targets to the viewport.
                let left = x(layer.start_sec);
                let right = x(layer.end_sec).max(left + 1.);
                let half = if stacked { 11.5 } else { 10. };
                let full =
                    Rect::from_min_max(Pos2::new(left, cy - half), Pos2::new(right, cy + half));
                let visible = Rect::from_x_y_ranges(ruler.x_range(), row.y_range());
                let clip = full.intersect(visible);
                let focus = selected && !state.is_multi();
                let grip = stacked && !focus && !state.editing_keys() && !layer.is_group;
                let grip_rect =
                    Rect::from_center_size(row.right_center() - Vec2::X * 13., Vec2::new(26., 24.));
                if grip {
                    let handle = ui
                        .interact(grip_rect, id.with("grip"), Sense::click_and_drag())
                        .on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text("Drag to reorder");
                    if !holding && (handle.drag_started() || row_hold(&handle)) {
                        event = Some((index, RowAction::Reorder));
                    } else if handle.clicked() {
                        event = Some((index, RowAction::Pick));
                    }
                    if !clip.is_positive() {
                        paint_grip(&paint, grip_rect, p.text_muted);
                    }
                }
                if !clip.is_positive() {
                    continue;
                }
                let (base, band) = if layer.is_group {
                    match layer.group_mode {
                        GroupMode::Normal => (
                            Color32::from_rgb(236, 107, 136),
                            Some(Color32::from_rgb(214, 85, 114)),
                        ),
                        GroupMode::Mask => (
                            Color32::from_rgb(14, 165, 233),
                            Some(Color32::from_rgb(2, 132, 199)),
                        ),
                        GroupMode::Exclude => (
                            Color32::from_rgb(245, 158, 11),
                            Some(Color32::from_rgb(217, 119, 6)),
                        ),
                    }
                } else if layer.kind == LayerKind::Camera {
                    (p.camera, Some(Color32::from_white_alpha(35)))
                } else if crate::audio::is_audio(layer) {
                    (layer.color32(), Some(Color32::from_white_alpha(18)))
                } else if layer.kind == LayerKind::Shape && layer.fill_mode == FillMode::Solid {
                    (
                        Color32::from_rgb(13, 199, 196),
                        Some(Color32::from_black_alpha(10)),
                    )
                } else {
                    (layer.kind.timeline_color(), None)
                };
                let base = match layer.kind {
                    LayerKind::Shape if layer.vector.is_some() => Color32::from_rgb(67, 188, 230),
                    LayerKind::Text => Color32::from_rgb(231, 169, 56),
                    LayerKind::Null => p.text_dim,
                    _ => base,
                };
                let base = layer
                    .media_display
                    .label
                    .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                    .unwrap_or(base);
                let band = band.or_else(|| focus.then(|| Color32::from_white_alpha(18)));
                let opacity = if layer.visible { 1.0 } else { 0.43 };
                let cp = ui.painter_at(clip);
                // Bound the submitted geometry even for hour-long layers. A
                // hidden edge must not produce a rounded cap on the viewport.
                let shape = full.intersect(visible.expand2(Vec2::new(5., 0.)));
                cp.rect_filled(shape, 2.5, base.gamma_multiply(opacity));
                if let Some(band) = band {
                    let period = if stacked { 12. } else { 18. };
                    let mut xx =
                        clip.left() - (clip.left() - left).rem_euclid(period) + period * 0.5;
                    while xx < clip.right() {
                        cp.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(xx, clip.top()),
                                Vec2::new(period * 0.5, clip.height()),
                            ),
                            0.0,
                            band.gamma_multiply(opacity),
                        );
                        xx += period;
                    }
                } else if layer.fill_mode == FillMode::Gradient {
                    crate::inspector::paint_gradient_stops(&cp, full, &layer.gradient_stops);
                }
                if let Some((peaks, offset, rate)) = crate::audio::waveform(&state.project, layer) {
                    let clock = crate::audio::SourceClock::new(layer);
                    let origin = x(layer.start_sec);
                    let width = (x(layer.end_sec) - origin).max(1.);
                    let seconds_per_pixel = (layer.end_sec - layer.start_sec) / width;
                    let alpha = if layer.muted_audio || !layer.visible {
                        55
                    } else {
                        213
                    };
                    let pen = Stroke::new(1., Color32::from_white_alpha(alpha));
                    let mut px = clip.left() + 1.;
                    while px < clip.right() {
                        let time = layer.start_sec + (px - origin) * seconds_per_pixel;
                        let frac = offset + clock.elapsed(time.into()) as f32 * rate;
                        if let Some(v) = peaks
                            .get((frac * peaks.len() as f32) as usize)
                            .and_then(|v| v.as_u64())
                        {
                            let amplitude = (v.min(255) as f32 / 255. * 7.).max(0.5);
                            cp.vline(px, cy - amplitude..=cy + amplitude, pen);
                        }
                        px += 2.;
                    }
                }
                if selected {
                    cp.rect_stroke(
                        shape,
                        2.5,
                        Stroke::new(1.5, p.text),
                        egui::StrokeKind::Inside,
                    );
                }
                // Leave a usable body between the two hit targets even at
                // one frame. The painted clip still marks the real endpoints.
                let pad = ((16. - (x(layer.end_sec) - x(layer.start_sec))) * 0.5).max(0.);
                if focus && !state.editing_keys() {
                    for (time, side, label) in
                        [(layer.start_sec, -1., "‹"), (layer.end_sec, 1., "›")]
                    {
                        let center = Pos2::new(x(time) + side * (11. + pad), cy);
                        let cap = Rect::from_center_size(center, Vec2::new(22., 20.));
                        if ruler.left() <= cap.left() && cap.right() <= ruler.right() {
                            paint.rect_filled(cap, 8., Color32::WHITE);
                            paint.rect_filled(
                                Rect::from_center_size(
                                    center - Vec2::X * (6. * side),
                                    Vec2::new(11., 20.),
                                ),
                                0.,
                                Color32::WHITE,
                            );
                            paint.text(
                                center,
                                Align2::CENTER_CENTER,
                                label,
                                theme::font_bold(16.),
                                p.ink,
                            );
                            let handle = ui
                                .interact(
                                    cap.expand2(Vec2::new(0., 2.)),
                                    id.with(label),
                                    Sense::click_and_drag(),
                                )
                                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                            if handle.drag_started() {
                                event = Some((
                                    index,
                                    RowAction::Drag(if side < 0. {
                                        Edge::Start
                                    } else {
                                        Edge::End
                                    }),
                                ));
                            } else if handle.clicked() {
                                event = Some((index, RowAction::Seek(time)));
                            }
                        }
                    }
                }
                let mut target = clip;
                if grip {
                    paint_grip(
                        &paint,
                        grip_rect,
                        if clip.contains(grip_rect.center()) {
                            Color32::from_black_alpha(130)
                        } else {
                            p.text_muted
                        },
                    );
                    target.max.x = target.right().min(grip_rect.left()).max(target.left());
                }
                if layer.is_group && clip.width() >= 58. {
                    let edit = Rect::from_center_size(
                        clip.right_center() - Vec2::new(23.0, 0.0),
                        Vec2::new(40.0, 17.0),
                    );
                    target.max.x = edit.left() - 1.0;
                    let r = ui.interact(edit, id.with("edit"), Sense::click());
                    cp.rect_filled(
                        edit,
                        4.0,
                        p.ink.gamma_multiply(if r.hovered() { 0.55 } else { 0.3 }),
                    );
                    cp.rect_stroke(
                        edit,
                        4.0,
                        Stroke::new(1.0, Color32::from_white_alpha(72)),
                        egui::StrokeKind::Inside,
                    );
                    cp.text(
                        edit.center(),
                        Align2::CENTER_CENTER,
                        "Edit ›",
                        theme::font_bold(10.0),
                        Color32::WHITE,
                    );
                    if r.on_hover_text("Edit Group").clicked() {
                        event = Some((index, RowAction::Edit));
                    }
                }
                let camera = layer.kind == LayerKind::Camera && !focus;
                if camera {
                    let block = Rect::from_min_size(full.min, Vec2::splat(20.0));
                    cp.rect_filled(block, 3.0, Color32::WHITE);
                    cp.text(
                        block.center(),
                        Align2::CENTER_CENTER,
                        "‹",
                        theme::font_bold(14.0),
                        p.camera,
                    );
                }
                let mut label = std::borrow::Cow::Borrowed(layer.name.as_str());
                fn enabled_effects(layer: &crate::state::Layer) -> usize {
                    layer.effects.iter().filter(|e| e.enabled).count()
                        + layer.children.iter().map(enabled_effects).sum::<usize>()
                }
                let count = enabled_effects(layer);
                let mut label_offset = 0.;
                if count > 0 && full.width() > 32. {
                    let badge = Rect::from_min_size(
                        full.left_center() + Vec2::new(3., -7.),
                        Vec2::new(29., 14.),
                    );
                    cp.rect_filled(badge, 3., Color32::from_black_alpha(132));
                    cp.text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        format!("FX {count}"),
                        theme::font_bold(9.),
                        Color32::WHITE,
                    );
                    label_offset = 31.;
                }
                if layer.is_group {
                    label
                        .to_mut()
                        .push_str(&format!(" ({})", layer.children.len()));
                }
                if (layer.speed - 1.0).abs() > 0.0001 {
                    label.to_mut().push_str(&format!(" · {:.2}x", layer.speed));
                }
                if layer.muted_audio {
                    label.to_mut().push_str(" · M");
                }
                let bright = u32::from(base.r()) * 299
                    + u32::from(base.g()) * 587
                    + u32::from(base.b()) * 114
                    > 145000;
                if crate::audio::is_audio(layer) {
                    let max_x =
                        (full.left() + label.chars().count() as f32 * 6. + 12.).min(target.right());
                    if max_x > clip.left() {
                        cp.rect_filled(
                            Rect::from_min_max(clip.min, Pos2::new(max_x, clip.bottom())),
                            3.,
                            Color32::from_black_alpha(100),
                        );
                    }
                }
                ui.painter_at(target).text(
                    full.left_center()
                        + Vec2::new(
                            label_offset
                                + if camera {
                                    26.
                                } else if stacked {
                                    14.
                                } else {
                                    7.
                                },
                            0.,
                        ),
                    Align2::LEFT_CENTER,
                    label,
                    if stacked {
                        theme::font_regular(11.5)
                    } else {
                        theme::font_semibold(10.)
                    },
                    if bright && !crate::audio::is_audio(layer) {
                        Color32::from_rgb(11, 29, 38)
                    } else {
                        Color32::WHITE
                    },
                );
                let r = ui
                    .interact(
                        target
                            .expand2(Vec2::new(pad, 0.))
                            .intersect(Rect::from_x_y_ranges(ruler.x_range(), body.y_range())),
                        id.with("clip"),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::Grab);
                let editing_keys = selected && state.editing_keys();
                let mut nearest = None;
                let offset = if editing_keys {
                    let rate = scroll.map_or(
                        ruler.width() / state.duration_sec.max(0.001),
                        |(_, rate)| rate,
                    );
                    crate::key_editor::drag_frames(&r, rate / state.fps())
                } else {
                    None
                };
                if selected && state.tab == InspectorTab::Transform {
                    let mut best = 10.;
                    for k in &layer.transform_keyframes {
                        if editing_keys && k.channel != state.transform_channel {
                            continue;
                        }
                        let picked = editing_keys
                            && state.key_selection.as_ref().unwrap().contains(k.time_sec);
                        let time = if let Some(delta) = offset.filter(|_| picked) {
                            ((k.time_sec * state.fps()).round() + delta as f32) / state.fps()
                        } else {
                            k.time_sec
                        };
                        let center = Pos2::new(x(time), cy);
                        if !target.expand(1.).contains(center) {
                            continue;
                        }
                        let radius = if picked { 7. } else { 5. };
                        let points =
                            [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y].map(|d| center + d * radius);
                        cp.add(egui::Shape::convex_polygon(
                            points.to_vec(),
                            if k.channel != state.transform_channel {
                                Color32::from_white_alpha(75)
                            } else if picked
                                || (!editing_keys
                                    && (state.playhead_sec - k.time_sec).abs() < 0.5 / state.fps())
                            {
                                p.mint
                            } else {
                                Color32::WHITE
                            },
                            Stroke::new(1., p.ink),
                        ));
                        if let Some(pos) = pointer {
                            let distance = (center.x - pos.x).abs();
                            if distance < best {
                                best = distance;
                                nearest = Some(k.time_sec);
                            }
                        }
                    }
                }
                if focus && state.tab != InspectorTab::Transform {
                    let mut best = 10.;
                    let mut mark = |time: f32| {
                        let center = Pos2::new(x(time), cy);
                        if !target.expand(1.).contains(center) {
                            return;
                        }
                        let points =
                            [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y].map(|d| center + d * 5.);
                        let on = (state.playhead_sec - time).abs() < 0.5 / state.fps();
                        paint.add(egui::Shape::convex_polygon(
                            points.to_vec(),
                            if on { p.mint } else { Color32::WHITE },
                            Stroke::new(1., p.ink),
                        ));
                        if let Some(pos) = pointer {
                            let distance = (center.x - pos.x).abs();
                            if distance < best {
                                best = distance;
                                nearest = Some(time);
                            }
                        }
                    };
                    match state.tab {
                        InspectorTab::ColorFill => {
                            layer.color_keyframes.iter().for_each(|k| mark(k.time_sec))
                        }
                        InspectorTab::Blending => layer
                            .opacity_keyframes
                            .iter()
                            .for_each(|k| mark(k.time_sec)),
                        InspectorTab::EditShape if layer.vector.is_some() => layer
                            .vector
                            .as_ref()
                            .unwrap()
                            .keys
                            .iter()
                            .for_each(|k| mark(k.time_sec)),
                        InspectorTab::EditShape => layer
                            .transform_keyframes
                            .iter()
                            .for_each(|k| mark(k.time_sec)),
                        InspectorTab::BorderShadow => layer
                            .border_shadow_keyframes
                            .iter()
                            .for_each(|k| mark(k.time_sec)),
                        InspectorTab::Effects => {
                            if let Some(e) = layer
                                .effects
                                .iter()
                                .find(|e| state.expanded_effect.as_ref() == Some(&e.id))
                            {
                                for k in e.keyframes.values().flatten() {
                                    mark(layer.start_sec + k.frame as f32 / state.fps());
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(delta) = offset.filter(|_| r.drag_stopped()) {
                    event = Some((index, RowAction::ShiftKeys(delta)));
                }
                if r.clicked() && (!editing_keys || nearest.is_some()) {
                    event = Some((index, nearest.map_or(RowAction::Pick, RowAction::Seek)));
                }
                if !editing_keys && !holding && row_hold(&r) {
                    event = Some((index, RowAction::Reorder));
                } else if r.drag_started() {
                    if scroll.is_some() && vertical(&r) {
                        begin_swipe = true;
                    } else if !editing_keys {
                        event = Some((index, RowAction::Drag(Edge::Move)));
                    }
                }
            }
            if scroll.is_some() && !holding {
                let (down, delta) = ui.input(|i| {
                    let delta = if begin_swipe {
                        i.pointer.total_drag_delta().unwrap_or_default()
                    } else {
                        i.pointer.delta()
                    };
                    (
                        i.focused && i.pointer.primary_down() && !i.pointer.primary_pressed(),
                        delta,
                    )
                });
                let scrolling = ui.data_mut(|data| {
                    let active = data.get_temp_mut_or_default::<bool>(swipe_id);
                    *active = begin_swipe || (*active && down);
                    *active
                });
                if scrolling {
                    ui.scroll_with_delta(Vec2::new(0., delta.y));
                }
            }
        };
        if let Some(top) = held_origin {
            let first = ((body.top() - top) / ROW_STRIDE).floor() as usize;
            let end = ((body.bottom() - top) / ROW_STRIDE).ceil() as usize;
            rows(ui, first..end.min(count));
        } else {
            area.show_rows(ui, 24., count, rows);
        }
    });

    if background_tapped {
        state.select_layer(None);
        ui.ctx().request_repaint();
    }
    if let Some((i, action)) = event.filter(|_| !holding && state.timeline_drag_start.is_none()) {
        let Some(layer) = state.active_layers().get(i) else {
            return;
        };
        let id = layer.id.clone();
        match action {
            RowAction::Seek(time) => state.pick_key(time),
            RowAction::ShiftKeys(delta) => state.edit_keys(crate::key_editor::Edit::Shift(delta)),
            RowAction::Edit => {
                state.select_layer(Some(id));
                state.enter_selected_group();
            }
            RowAction::Pick => {
                let (mods, now) = ui.input(|i| (i.modifiers, i.time));
                let double = layer.is_group
                    && !state.is_multi()
                    && mods.is_none()
                    && state
                        .last_tap
                        .as_ref()
                        .is_some_and(|(prev, t)| *prev == id && now - *t < 0.38);
                state.pick_layer(&id, mods);
                if state.is_multi() {
                    state.inspector_open = false;
                    state.last_tap = None;
                } else {
                    state.last_tap = Some((id, now));
                }
                if double {
                    state.enter_selected_group();
                }
            }
            RowAction::Visibility => {
                state.record_history();
                if let Some(l) = state.active_layers_mut().get_mut(i) {
                    l.visible = !l.visible;
                }
                state.dirty = true;
            }
            RowAction::Drag(edge) => {
                if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                    let rate = scroll.map_or(
                        ruler.width() / state.duration_sec.max(0.001),
                        |(_, rate)| rate,
                    );
                    state.begin_clip_drag(id, edge, pos.x, rate);
                    update_drag(ui.ctx(), state);
                }
            }
            RowAction::Sweep => {
                state.last_tap = None;
                let select = !state.is_multi() || !state.selected_ids.contains(&id);
                if state.is_multi() {
                    state.toggle_multi_selection(&id);
                } else {
                    state.select_layer(Some(id));
                }
                state.multi_select_mode = true;
                state.inspector_open = false;
                state.ms_align_open = false;
                state.timeline_sweep = Some(crate::state::SelectionSweep { last: i, select });
                ui.ctx().request_repaint();
            }
            RowAction::Reorder => {
                state.last_tap = None;
                state.timeline_reorder_drag = Some(id);
                ui.ctx().request_repaint();
            }
        }
    }
    if !state.holding_track() {
        return;
    }
    let (cancel, released) = ui.input(|i| (gesture_canceled(i), i.pointer.primary_released()));
    if cancel {
        state.timeline_reorder_drag = None;
        state.timeline_reorder_target = None;
        state.timeline_sweep = None;
        ui.ctx().request_repaint();
        return;
    }
    ui.data_mut(|d| {
        d.insert_temp(drag_origin, origin);
        if released {
            // A finger at the edge may cover only a sliver of the last row.
            // Keep that entire row visible after autoscroll stops.
            let mut offset = (body.top() - origin).max(0.);
            if let Some(index) = drop_target.or_else(|| state.timeline_sweep.map(|s| s.last)) {
                let top = index as f32 * ROW_STRIDE;
                offset = offset.min(top).max(top + 24. - body.height()).max(0.);
            }
            d.insert_temp(drag_origin.with("resume"), offset);
        }
    });
    if let Some(sweep) = state.timeline_sweep {
        if let Some(to) = drop_target.filter(|&to| to != sweep.last) {
            // Process skipped rows too, and don't invert them on backtracking.
            let mut index = sweep.last;
            while index != to {
                if index < to {
                    index += 1;
                } else {
                    index -= 1;
                }
                let Some(layer) = state.active_layers().get(index) else {
                    continue;
                };
                if state.selected_ids.contains(&layer.id) != sweep.select {
                    let id = layer.id.clone();
                    state.toggle_multi_selection(&id);
                }
            }
            state.inspector_open = false;
            state.timeline_sweep = Some(crate::state::SelectionSweep { last: to, ..sweep });
            ui.ctx().request_repaint();
        }
        if released {
            state.timeline_sweep = None;
            ui.ctx().request_repaint();
        }
    } else {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if pointer.is_some() {
            state.timeline_reorder_target = drop_target;
        }
        if released {
            ui.ctx().request_repaint();
            if let (Some(from), Some(to), Some(id)) = (
                from,
                state.timeline_reorder_target.take(),
                state.timeline_reorder_drag.take(),
            ) {
                state.reorder_active_layer(&id, to + usize::from(to > from));
            }
        }
    }
}

pub(crate) fn draw_footer(ui: &mut egui::Ui, state: &mut EditorState, panel: Rect) {
    let p = theme::palette();
    let rect = Rect::from_min_max(
        Pos2::new(panel.left(), panel.bottom() - FOOTER_HEIGHT),
        panel.max,
    );
    ui.painter().rect_filled(rect, 0.0, p.panel);
    ui.painter()
        .hline(rect.x_range(), rect.top(), Stroke::new(1.0, p.border));
    let stride =
        ((rect.width() - 42.0) / 9.0).clamp(18.0, if state.is_multi() { 38. } else { 32. });
    let at = |x: f32| {
        Rect::from_center_size(
            Pos2::new(x, rect.center().y),
            Vec2::new((stride - 2.0).min(32.0), 30.0),
        )
    };
    let first = rect.left() + 31.;
    let last = rect.right() - 31.;
    let painter = ui.painter().clone();
    let frame = |r: Rect, color| {
        painter.rect_filled(r, 7., color);
        painter.rect_stroke(r, 7., Stroke::new(1., p.border), egui::StrokeKind::Inside);
    };
    if state.is_multi() {
        use MultiTimingAction::*;
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("{} selected", state.selected_ids.len()),
            theme::font_semibold(11.0),
            p.text_muted,
        );
        for (x, action, label) in [
            (first, TrimToPlayhead, "Trim to Playhead"),
            (first + stride, MoveToPlayhead, "Move to Playhead"),
            (last - 2.0 * stride, AlignStart, "Align Start"),
            (last - stride, Sequence, "Sequence / Stagger"),
            (last, AlignEnd, "Align End"),
        ] {
            frame(at(x), p.surface);
            if widgets::transport_button(ui, at(x), Icon::Timing(action), 17.0, false, label)
                .clicked()
            {
                state.apply_multi_timing(action);
            }
        }
        return;
    }
    frame(at(first), p.surface);
    frame(at(last), p.surface);
    frame(
        Rect::from_center_size(rect.center(), Vec2::new(7. * stride + 8., 32.)),
        p.header,
    );
    ui.painter().rect_filled(
        at(rect.center().x).shrink2(Vec2::new(0., 2.)),
        5.,
        p.surface_hover,
    );
    if widgets::transport_button(
        ui,
        at(first),
        Icon::Speed,
        17.0,
        state.transform_curve_open,
        "Easing",
    )
    .clicked()
    {
        crate::inspector::open_curve(state);
    }
    let menu =
        widgets::transport_button(ui, at(last), Icon::Duplicate, 16.0, false, "Layer Options");
    layer_menu(&menu, state);
    for (offset, (icon, tip)) in [
        (Icon::TrimLeft, "Trim Left"),
        (Icon::Extend(true), "Extend Start"),
        (Icon::Cut(true), "Split Left"),
        (Icon::Split, "Split at Playhead"),
        (Icon::Cut(false), "Split Right"),
        (Icon::Extend(false), "Extend End"),
        (Icon::TrimRight, "Trim Right"),
    ]
    .into_iter()
    .enumerate()
    {
        let b = at(rect.center().x + (offset as f32 - 3.0) * stride);
        if widgets::transport_button(ui, b, icon, 16.0, false, tip).clicked()
            && state.selected().is_some()
        {
            match offset {
                0 | 6 => state.trim_selected_to_playhead(offset == 0),
                1 | 5 => state.align_to_frame(
                    offset == 1,
                    false,
                    if offset == 1 {
                        0
                    } else {
                        state.frame(state.duration_sec)
                    },
                ),
                _ => {
                    let left = state.selected_layer.clone();
                    state.split_at_playhead();
                    if offset == 2 {
                        state.select_layer(left);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::LayerKind;
    use exoalight_shared::project::{FrameRate, Project};

    fn state_with_two_layers() -> EditorState {
        let mut project = Project::new(
            "timeline-interaction-test",
            "Timeline Interaction Test",
            1920,
            1080,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        project.duration_frames = 480;
        let mut state = EditorState::new(project, None);
        state.add_layer(LayerKind::Shape, "First", "Rectangle", Color32::WHITE);
        state.add_layer(LayerKind::Shape, "Second", "Rectangle", Color32::WHITE);
        state
    }

    fn draw_frame(
        context: &egui::Context,
        state: &mut EditorState,
        events: Vec<egui::Event>,
    ) -> Rect {
        draw_frame_after(context, state, events, 1.0 / 60.0)
    }

    fn draw_frame_after(
        context: &egui::Context,
        state: &mut EditorState,
        events: Vec<egui::Event>,
        seconds: f64,
    ) -> Rect {
        let screen_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0));
        let mut panel_rect = None;
        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                time: Some(context.input(|i| i.time) + seconds),
                events,
                ..Default::default()
            },
            |context| {
                egui::Area::new(egui::Id::unique("timeline-interaction-test"))
                    .fixed_pos(Pos2::ZERO)
                    .show(context, |ui| {
                        ui.set_min_size(screen_rect.size());
                        panel_rect = Some(ui.available_rect_before_wrap());
                        draw(ui, state);
                    });
            },
        );
        output.drop_without_applying_deltas();
        panel_rect.expect("timeline area should be rendered")
    }

    fn click_event(position: Pos2, modifiers: egui::Modifiers) -> Vec<egui::Event> {
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(position),
            egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers,
            },
            egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers,
            },
        ]
    }

    #[test]
    fn timeline_shift_click_selects_the_layer_range() {
        let context = egui::Context::default();
        theme::apply(&context);
        let mut state = state_with_two_layers();
        let ordered_ids = state
            .active_layers()
            .iter()
            .map(|layer| layer.id.clone())
            .collect::<Vec<_>>();
        draw_frame(&context, &mut state, Vec::new());
        draw_frame(
            &context,
            &mut state,
            click_event(Pos2::new(500.0, 72.0), egui::Modifiers::NONE),
        );
        assert_eq!(state.selected_ids, vec![ordered_ids[0].clone()]);

        state.multi_select_mode = true;
        draw_frame(
            &context,
            &mut state,
            click_event(
                Pos2::new(500.0, 99.0),
                egui::Modifiers {
                    shift: true,
                    ..Default::default()
                },
            ),
        );
        assert_eq!(state.selected_ids, ordered_ids);
    }

    #[test]
    fn timeline_multi_select_button_is_visible_and_toggles_mode() {
        let context = egui::Context::default();
        theme::apply(&context);
        let mut state = state_with_two_layers();
        draw_frame(&context, &mut state, Vec::new());
        let panel = draw_frame(&context, &mut state, Vec::new());
        // The wide transport ends at Add. Its separate mobile-only view
        // control no longer occupies a slot to the right of this button.
        let multi_center = Pos2::new(panel.right() - 66.0, panel.top() + 19.0);
        draw_frame(
            &context,
            &mut state,
            click_event(multi_center, egui::Modifiers::NONE),
        );
        assert!(state.multi_select_mode);
        assert!(!state.inspector_open || state.tab != InspectorTab::Add);
        draw_frame(
            &context,
            &mut state,
            click_event(multi_center, egui::Modifiers::NONE),
        );
        assert!(!state.multi_select_mode);
    }

    fn button(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn press(ctx: &egui::Context, state: &mut EditorState, pos: Pos2) {
        draw_frame(
            ctx,
            state,
            vec![egui::Event::PointerMoved(pos), button(pos, true)],
        );
    }

    #[test]
    fn timing_drag_caps_live_cancel_and_commit() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut s = state_with_two_layers();
        s.layers[0].end_sec = 2.;
        let count = s.undo_stack.len();
        draw_frame(&ctx, &mut s, vec![]);
        let panel = draw_frame(&ctx, &mut s, vec![]);
        let rate = (panel.width() - 96.) / 9.;
        let left = Pos2::new(panel.center().x - 11., panel.top() + 76.);
        let right = left + Vec2::X * (22. + 2. * rate);
        press(&ctx, &mut s, right);
        let moved = right + Vec2::X * rate;
        draw_frame(&ctx, &mut s, vec![egui::Event::PointerMoved(moved)]);
        assert_eq!((s.layers[0].start_sec, s.layers[0].end_sec), (0., 3.));
        assert_eq!(s.undo_stack.len(), count);
        let info = s.timeline_drag_start.as_ref().unwrap().readout(&s);
        assert_eq!(
            info,
            [
                "00:00:00",
                "00:03:00",
                "00:03:00",
                "00:00:00",
                "00:03:00",
                "+00:01:00"
            ]
        );
        let cancel = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        draw_frame(&ctx, &mut s, vec![cancel]);
        draw_frame(&ctx, &mut s, vec![button(moved, false)]);
        assert_eq!(s.layers[0].end_sec, 2.);
        assert_eq!(s.undo_stack.len(), count);
        for (from, by) in [(right, rate), (left, rate)] {
            press(&ctx, &mut s, from);
            for step in 1..=5 {
                draw_frame(
                    &ctx,
                    &mut s,
                    vec![egui::Event::PointerMoved(
                        from + Vec2::X * by * step as f32 / 5.,
                    )],
                );
            }
            draw_frame(&ctx, &mut s, vec![button(from + Vec2::X * by, false)]);
        }
        assert_eq!((s.layers[0].start_sec, s.layers[0].end_sec), (1., 3.));
        assert_eq!(s.undo_stack.len(), count + 2);
        s.undo();
        assert_eq!((s.layers[0].start_sec, s.layers[0].end_sec), (0., 3.));
        s.redo();
        s.sync_project().unwrap();
        let reopened = EditorState::new(s.project, None);
        assert_eq!(
            (reopened.layers[0].start_sec, reopened.layers[0].end_sec),
            (1., 3.)
        );
    }

    #[test]
    fn timing_touch_cancel_reverts_a_one_frame_move() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut s = state_with_two_layers();
        s.layers[0].end_sec = 1. / 30.;
        let count = s.undo_stack.len();
        draw_frame(&ctx, &mut s, vec![]);
        let panel = draw_frame(&ctx, &mut s, vec![]);
        let p = Pos2::new(panel.center().x + 2., panel.top() + 76.);
        press(&ctx, &mut s, p);
        let pos = p + Vec2::X * 55.;
        draw_frame(&ctx, &mut s, vec![egui::Event::PointerMoved(pos)]);
        assert!(s.layers[0].start_sec > 0.);
        assert_eq!(
            s.frame(s.layers[0].end_sec) - s.frame(s.layers[0].start_sec),
            1
        );
        let event = egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(1),
            phase: egui::TouchPhase::Cancel,
            pos,
            force: None,
        };
        draw_frame(
            &ctx,
            &mut s,
            vec![event, button(pos, false), egui::Event::PointerGone],
        );
        assert_eq!((s.layers[0].start_sec, s.layers[0].end_sec), (0., 1. / 30.));
        assert_eq!(s.undo_stack.len(), count);
    }

    #[test]
    fn timing_actions_snap_and_frame_limits() {
        let mut s = state_with_two_layers();
        let id = s.layers[0].id.clone();
        let span = |s: &EditorState| [s.frame(s.layers[0].start_sec), s.frame(s.layers[0].end_sec)];
        s.seek_frame(60);
        s.trim_selected_to_playhead(false);
        assert_eq!(span(&s), [0, 60]);
        s.seek_frame(181);
        s.trim_selected_to_playhead(false);
        assert_eq!(span(&s), [0, 181]);
        s.seek_frame(121);
        s.trim_selected_to_playhead(true);
        assert_eq!(span(&s), [121, 181]);
        s.seek_frame(0);
        s.align_to_playhead(true, true);
        assert_eq!(span(&s), [0, 60]);
        s.seek_frame(303);
        s.align_to_playhead(false, true);
        assert_eq!(span(&s), [243, 303]);
        s.markers.push(4.);
        s.layers[1].start_sec = 6.;
        s.snapping = true;
        s.begin_clip_drag(id.clone(), Edge::Move, 0., 90.);
        for target in [120, 180, 303] {
            s.adjust_clip(target - 243 + 1, true);
            assert_eq!(span(&s), [target, target + 60]);
        }
        s.adjust_clip(61, false);
        assert_eq!(span(&s), [304, 364]);
        s.finish_clip_drag(true);
        let before = s.undo_stack.len();
        s.begin_clip_drag(id.clone(), Edge::Start, 0., 90.);
        s.adjust_clip(999, false);
        assert_eq!(span(&s), [302, 303]);
        s.adjust_clip(0, false);
        s.finish_clip_drag(false);
        assert_eq!(s.undo_stack.len(), before);
        s.begin_clip_drag(id, Edge::End, 0., 90.);
        s.adjust_clip(-999, false);
        assert_eq!(span(&s), [243, 244]);
        s.adjust_clip(600, false);
        s.finish_clip_drag(false);
        assert_eq!(span(&s), [243, 903]);
        assert_eq!(s.project.duration_frames, 903);
        for n in 0..903 {
            assert_eq!(s.timecode_at(n as f32 / 30.), s.frame_code(n));
        }
    }

    #[test]
    fn layer_row_hold_reorders_both_directions_and_undo_restores_order() {
        for (x, from, to) in [(200., 0, 1), (550., 1, 0)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut state = state_with_two_layers();
            let history = state.undo_stack.len();
            let id = state.layers[from].id.clone();
            let row = |i: usize| Pos2::new(x, 76. + i as f32 * 27.);
            draw_frame(&ctx, &mut state, vec![]);
            draw_frame(&ctx, &mut state, vec![]);
            press(&ctx, &mut state, row(from));
            draw_frame_after(&ctx, &mut state, vec![], 0.3);
            assert!(state.timeline_reorder_drag.is_none());
            draw_frame_after(&ctx, &mut state, vec![], 0.15);
            assert_eq!(state.timeline_reorder_drag.as_ref(), Some(&id));
            draw_frame(&ctx, &mut state, vec![egui::Event::PointerMoved(row(to))]);
            assert_eq!(state.timeline_reorder_target, Some(to));
            draw_frame(&ctx, &mut state, vec![button(row(to), false)]);
            assert_eq!(state.layers[to].id, id);
            assert!(state.layers[to].visible);
            assert_eq!(state.undo_stack.len(), history + 1);
            assert!(state.timeline_reorder_drag.is_none());
            state.undo();
            assert_eq!(state.layers[from].id, id);
        }
    }

    #[test]
    fn layer_pill_taps_and_stationary_holds_are_distinct() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut state = state_with_two_layers();
        let eye = Pos2::new(22., 103.);
        let thumb = Pos2::new(46., 103.);
        let selected = state.selected_layer.clone();
        let history = state.undo_stack.len();
        draw_frame(&ctx, &mut state, vec![]);
        draw_frame(&ctx, &mut state, vec![]);
        for pos in [eye, thumb] {
            press(&ctx, &mut state, pos);
            draw_frame_after(&ctx, &mut state, vec![], 0.5);
            draw_frame(&ctx, &mut state, vec![button(pos, false)]);
            assert!(state.layers[1].visible);
            assert!(state.is_multi());
            assert_eq!(state.selected_ids, [state.layers[1].id.clone()]);
            assert_eq!(state.undo_stack.len(), history);
            state.multi_select_mode = false;
            state.select_layer(selected.clone());
            draw_frame(&ctx, &mut state, vec![]);
        }
        draw_frame(&ctx, &mut state, click_event(eye, egui::Modifiers::NONE));
        assert!(!state.layers[1].visible);
        assert_eq!(state.selected_layer, selected);
        draw_frame(&ctx, &mut state, click_event(thumb, egui::Modifiers::NONE));
        assert_eq!(state.selected_layer.as_ref(), Some(&state.layers[1].id));
    }

    #[test]
    fn hold_and_sweep_selects_skipped_rows_and_never_toggles_visibility() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut state = state_with_two_layers();
        for _ in 0..5 {
            state.add_layer(LayerKind::Shape, "Extra", "Rectangle", Color32::WHITE);
        }
        state.select_layer(None);
        let history = state.undo_stack.len();
        let row = |n: usize| Pos2::new(22., 76. + n as f32 * ROW_STRIDE);
        draw_frame(&ctx, &mut state, vec![]);
        draw_frame(&ctx, &mut state, vec![]);
        for (start, end, remaining) in [(0, 5, 6), (5, 2, 2)] {
            press(&ctx, &mut state, row(start));
            draw_frame_after(&ctx, &mut state, vec![], 0.45);
            assert!(state.is_multi() && !state.inspector_open);
            assert!(state.timeline_sweep.is_some(), "hold on row {start}");
            for n in [end, start, end] {
                draw_frame(&ctx, &mut state, vec![egui::Event::PointerMoved(row(n))]);
                assert_eq!(state.selected_ids.len(), remaining);
            }
            draw_frame(
                &ctx,
                &mut state,
                vec![button(row(end), false), egui::Event::PointerGone],
            );
            assert!(!state.holding_track());
            assert_eq!(state.selected_ids.len(), remaining);
        }
        draw_frame(&ctx, &mut state, click_event(row(6), egui::Modifiers::NONE));
        assert!(state.selected_ids.contains(&state.layers[6].id));
        assert!(state.layers.iter().all(|l| l.visible));
        assert_eq!(state.undo_stack.len(), history);
    }

    #[test]
    fn cancel_reorder_keeps_order_selection_and_history() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut state = state_with_two_layers();
        state.select_layer(None);
        let id = state.layers[0].id.clone();
        let history = state.undo_stack.len();
        draw_frame(&ctx, &mut state, vec![]);
        draw_frame(&ctx, &mut state, vec![]);
        press(&ctx, &mut state, Pos2::new(200., 76.));
        draw_frame_after(&ctx, &mut state, vec![], 0.45);
        draw_frame(
            &ctx,
            &mut state,
            vec![egui::Event::PointerMoved(Pos2::new(200., 103.))],
        );
        assert_eq!(state.timeline_reorder_target, Some(1));
        draw_frame(&ctx, &mut state, vec![egui::Event::PointerGone]);
        assert!(!state.holding_track());
        assert!(state.selected_layer.is_none());
        assert_eq!(state.layers[0].id, id);
        assert_eq!(state.undo_stack.len(), history);
    }

    #[test]
    fn quick_swipe_and_old_right_grip_do_not_reorder() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut state = state_with_two_layers();
        let history = state.undo_stack.len();
        draw_frame(&ctx, &mut state, vec![]);
        draw_frame(&ctx, &mut state, vec![]);
        for x in [46., 989.] {
            press(&ctx, &mut state, Pos2::new(x, 76.));
            if x == 989. {
                draw_frame_after(&ctx, &mut state, vec![], 0.5);
            }
            let to = Pos2::new(x, 103.);
            draw_frame(&ctx, &mut state, vec![egui::Event::PointerMoved(to)]);
            draw_frame_after(&ctx, &mut state, vec![], 0.5);
            assert!(state.timeline_reorder_drag.is_none());
            draw_frame(&ctx, &mut state, vec![button(to, false)]);
            assert_eq!(state.undo_stack.len(), history);
        }
    }
}
