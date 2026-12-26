//! Portrait workspace. The preview, timeline and property panel share one column.
use crate::{
    inspector,
    state::{EditorState, InspectorTab},
    theme, timeline, viewport,
    widgets::{self, Icon},
};
use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, Vec2};

pub fn stacked(size: Vec2) -> bool {
    crate::app::is_mobile_layout(size.x) || (size.x <= 1024. && size.y > size.x)
}

pub fn back(state: &mut EditorState) {
    match state.tab {
        InspectorTab::EditShape if state.shape_curve_open => state.shape_curve_open = false,
        InspectorTab::Effects if state.expanded_effect.is_some() => state.expanded_effect = None,
        InspectorTab::ColorFill if state.color_curve_open => state.color_curve_open = false,
        InspectorTab::Blending if state.blending_curve_open => state.blending_curve_open = false,
        InspectorTab::Transform if state.transform_curve_open => state.transform_curve_open = false,
        InspectorTab::Transform if state.key_selection.is_some() => state.key_selection = None,
        InspectorTab::Browser if state.effect_detail.is_some() => {
            state.effect_detail = None;
            state.effect_guide = false;
        }
        InspectorTab::Browser if state.effect_favorites_only => state.effect_favorites_only = false,
        InspectorTab::Browser if state.effect_browser_category.is_some() => {
            state.effect_browser_category = None;
            state.effect_search.clear();
        }
        InspectorTab::Browser => state.tab = InspectorTab::Effects,
        InspectorTab::LayerActions | InspectorTab::Add => state.select_layer(None),
        _ if state.selected_layer.is_some() => state.tab = InspectorTab::LayerActions,
        _ => state.select_layer(None),
    }
}

/// Returns true only at the root of a project, where leaving must wait for save.
pub fn navigate_back(state: &mut EditorState) -> bool {
    if state.is_multi() {
        if state.ms_align_open {
            state.ms_align_open = false;
        } else {
            state.multi_select_mode = false;
            state.select_layer(None);
        }
    } else if state.inspector_open {
        back(state);
    } else if !state.group_path.is_empty() {
        let mut path = state.group_path.clone();
        path.pop();
        state.set_group_path(path);
        state.select_layer(None);
    } else {
        return true;
    }
    false
}

// The phone captures use 720 × 1430 app pixels after system bars. Keep
// the preview and transport stationary as the bottom tray opens.
fn layout(area: Rect, state: &EditorState) -> (Rect, Rect, Rect) {
    let h = area.height();
    let dock = state.inspector_open && !state.is_multi();
    let add = dock && state.tab == InspectorTab::Add;
    let compact = matches!(state.tab, InspectorTab::Transform);
    let min_tools = if add {
        181.
    } else if compact {
        211.
    } else {
        156.
    };
    let desired = if add {
        0.373
    } else if compact {
        0.365
    } else {
        0.296
    };
    let panel = if dock {
        (h * desired)
            .clamp(min_tools, if add || compact { 320. } else { 286. })
            .min(h * 0.48)
    } else {
        0.
    };
    let tracks_height = if dock {
        if add {
            (h * 0.113).max(72.)
        } else {
            (h * 0.186).clamp(100., 144.)
        }
    } else {
        (h * 0.485).max(166.)
    };
    let mut tools = area;
    tools.min.y = area.bottom() - panel;
    let mut tracks = area;
    tracks.max.y = tools.top();
    tracks.min.y = tracks.bottom() - tracks_height.min((h - panel) * 0.70);
    let mut stage = area;
    stage.max.y = tracks.top();
    let aspect = state.project.width.max(1) as f32 / state.project.height.max(1) as f32;
    let ideal = area.width() / aspect;
    // Reclaim unused portrait space for tracks only with the full timeline.
    if !dock && stage.height() > ideal && aspect < 1.2 {
        stage.max.y -= (stage.height() - ideal).min(h * 0.14);
        tracks.min.y = stage.bottom();
    }
    if dock && !add && (stage.height() > ideal && aspect <= 1.1) {
        let spare = (stage.height() - ideal).min(42.);
        stage.max.y -= spare;
        tracks.min.y = stage.bottom();
    }
    (stage, tracks, tools)
}

// Portrait tablets share the stacked workspace, but keep the panel open.
pub(crate) fn can_dismiss_panel(ui: &egui::Ui, state: &EditorState) -> bool {
    state.inspector_open
        && matches!(
            state.tab,
            InspectorTab::Transform | InspectorTab::LayerActions
        )
        && crate::app::is_mobile_layout(ui.ctx().content_rect().width())
        && !state.is_multi()
        && state.timeline_reorder_drag.is_none()
        && state.timeline_drag_start.is_none()
        && !egui::Popup::is_any_open(ui.ctx())
}

// Register before the controls so they own their taps and swipes.
pub(crate) fn panel_background_tapped(ui: &mut egui::Ui, state: &EditorState, area: Rect) -> bool {
    can_dismiss_panel(ui, state)
        && ui
            .interact(area, ui.scope_id().with("dismiss-panel"), Sense::click())
            .clicked()
}

pub fn workspace(ui: &mut egui::Ui, state: &mut EditorState, videos: &mut crate::media::Videos) {
    let area = ui.available_rect_before_wrap();
    let dock = state.inspector_open && !state.is_multi();
    if crate::text_tool::editing(state) {
        videos.update(ui.ctx(), state);
        if ui.input(|i| {
            i.pointer.any_pressed() || (!i.pointer.any_down() && !i.pointer.any_released())
        }) {
            state.inspector_drag_recorded = false;
        }
        crate::text_tool::phone(ui, state);
        return;
    }
    if dock && state.tab == InspectorTab::Browser {
        videos.update(ui.ctx(), state);
        inspector::draw(ui, state);
        return;
    }
    let (mut stage, mut tracks, mut tools) = layout(area, state);
    let adding = dock && state.tab == InspectorTab::Add;
    let reveal = ui.ctx().animate_bool_with_time_and_easing(
        ui.make_persistent_id("add-reveal"),
        adding,
        0.16,
        egui::emath::easing::cubic_out,
    );
    if adding {
        // Move the hit targets with the sheet and keep its final grid spacing.
        let offset = (1. - reveal) * 28.;
        tools = tools.translate(Vec2::Y * offset);
        tracks.max.y = tools.top();
    }
    // Give the held track room above and below without closing its inspector.
    let expanding = dock && state.timeline_reorder_drag.is_some();
    if expanding {
        let preceding = state
            .active_layers()
            .iter()
            .position(|l| Some(&l.id) == state.timeline_reorder_drag.as_ref())
            .unwrap_or_default();
        tracks.min.y = (tracks.top() - 24. - preceding as f32 * timeline::ROW_STRIDE)
            .max(area.top() + area.height() * 0.20);
        tracks.max.y = area.bottom();
        stage.max.y = tracks.top();
    }

    let dismiss = panel_background_tapped(ui, state, stage);
    let ctx = ui.ctx().clone();
    let mut section =
        |id, rect: Rect, state: &mut EditorState, draw: fn(&mut egui::Ui, &mut EditorState)| {
            ui.scope_builder(egui::UiBuilder::new().id_salt(id).max_rect(rect), |ui| {
                ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                if id == "tools" && adding {
                    ui.set_opacity(0.6 + reveal * 0.4);
                }
                draw(ui, state);
            });
        };
    section("tracks", tracks, state, transport);
    videos.update(&ctx, state);
    section("preview", stage, state, viewport::draw);
    if dock && !expanding {
        if state.tab == InspectorTab::Transform {
            let aspect = state.project.width as f32 / state.project.height.max(1) as f32;
            let size =
                viewport::fit_stage(stage, aspect, 0.).size() * (state.zoom_pct as f32 / 100.);
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("transform-stage-size"), size));
        }
        section("tools", tools, state, inspector::draw);
    }
    if dismiss {
        state.select_layer(None);
        ui.ctx().request_repaint();
    }
}

fn transport(ui: &mut egui::Ui, state: &mut EditorState) {
    timeline::update_drag(ui.ctx(), state);
    let panel = ui.available_rect_before_wrap();
    let p = theme::palette();
    let paint = ui.painter().clone();
    paint.rect_filled(panel, 0., p.tracks);
    let focused = state.inspector_open
        && !state.is_multi()
        && state.selected_layer.is_some()
        && state.tab != InspectorTab::Add;
    let bar_height = (panel.height() * 0.36).clamp(40., 46.);
    let bar = Rect::from_min_size(panel.min, Vec2::new(panel.width(), bar_height));
    paint.rect_filled(bar, 0., p.panel);
    let stride = bar.width() / 7.;
    let cell = |i: usize| {
        Rect::from_center_size(
            Pos2::new(bar.left() + (i as f32 + 0.5) * stride, bar.center().y),
            Vec2::new(stride.min(58.), bar_height - 2.),
        )
    };
    let play = if state.playing {
        Icon::Pause
    } else {
        Icon::Play
    };
    for (i, (icon, tip, enabled)) in [
        (Icon::Undo, "Undo", !state.undo_stack.is_empty()),
        (Icon::Redo, "Redo", !state.redo_stack.is_empty()),
        (Icon::Start, "Previous marker or start", true),
        (play, "Play / Pause", true),
        (Icon::End, "Next marker or end", true),
        (Icon::Duplicate, "Layer menu", true),
    ]
    .into_iter()
    .enumerate()
    {
        if !enabled {
            widgets::paint_icon(
                &paint,
                icon,
                Rect::from_center_size(cell(i).center(), Vec2::splat(17.)),
                p.text_dim,
            );
            continue;
        }
        let response = widgets::transport_button(
            ui,
            cell(i),
            icon,
            if i == 3 { 21. } else { 20. },
            i == 3 && state.playing,
            tip,
        );
        if i == 5 {
            timeline::layer_menu(&response, state);
        }
        if response.clicked() {
            match i {
                0 => state.undo(),
                1 => state.redo(),
                2 => state.jump_marker(false),
                3 => state.playing = !state.playing,
                4 => state.jump_marker(true),
                _ => {}
            }
        }
    }
    crate::preview::button(ui, state, cell(6));
    let center = bar.center().x;
    let ruler = Rect::from_min_max(
        bar.left_bottom(),
        Pos2::new(
            bar.right(),
            bar.bottom()
                + if focused {
                    (panel.height() - bar_height - 30.).clamp(30., 40.)
                } else {
                    38.
                },
        ),
    );
    let pixels_per_sec = (panel.width() / 3.6).clamp(64., 110.);
    let scrub = ui.interact(ruler, ui.scope_id().with("scrub"), Sense::click_and_drag());
    let badge = Rect::from_center_size(ruler.center() + Vec2::new(0., 6.), Vec2::new(70., 17.));
    // The empty area below the tick marks is also a dismissal target in
    // Layer Actions. Dragging anywhere on the ruler still scrubs.
    let tick_height = 11.;
    let dismiss_ruler = state.tab == InspectorTab::LayerActions
        && scrub.clicked()
        && can_dismiss_panel(ui, state)
        && scrub.interact_pointer_pos().is_some_and(|pos| {
            pos.y > ruler.top() + tick_height && !badge.expand2(Vec2::new(2., 6.)).contains(pos)
        });
    timeline::scrub_ruler(ui, state, &scrub, badge, pixels_per_sec, dismiss_ruler);
    let bottom = panel.bottom() - if state.is_multi() { 44. } else { 0. };
    let mut body = Rect::from_min_max(ruler.left_bottom(), Pos2::new(panel.right(), bottom));
    let surface = timeline::track_surface(ui, state, body, pixels_per_sec);
    let start = timeline::origin(state, center, pixels_per_sec);
    timeline::draw_ticks(&paint, ruler, start, pixels_per_sec, state);
    for t in &state.markers {
        let x = start + t * pixels_per_sec;
        if ruler.x_range().contains(x) {
            paint.vline(x, ruler.top()..=bottom, Stroke::new(1., p.marker));
            paint.circle_filled(Pos2::new(x, ruler.top() + 6.), 3.5, p.marker);
        }
    }
    if focused && body.height() >= 24. && state.timeline_reorder_drag.is_none() {
        body = Rect::from_center_size(body.center(), Vec2::new(body.width(), 24.));
    }
    if body.height() > 0. && !(state.inspector_open && state.tab == InspectorTab::Add) {
        let tracks = Rect::from_min_max(ruler.min + Vec2::new(62., 0.), ruler.max);
        timeline::draw_layers(
            ui,
            state,
            body,
            tracks,
            Some((start, pixels_per_sec)),
            &surface,
        );
    }
    timeline::timing_readout(ui, state, bar);
    let playhead_color = if state.has_marker_at_playhead() {
        p.marker
    } else {
        p.text
    };
    paint.vline(
        center,
        ruler.top()..=bottom,
        Stroke::new(1.2, playhead_color),
    );
    paint.rect_filled(badge, 4., p.surface);
    paint.text(
        badge.center(),
        Align2::CENTER_CENTER,
        state.timecode(),
        theme::font_regular(13.),
        p.text,
    );
    paint.hline(panel.x_range(), bar.bottom(), Stroke::new(1., p.border));
    paint.hline(
        panel.x_range(),
        panel.bottom() - 0.5,
        Stroke::new(1., p.border),
    );
    if dismiss_ruler {
        state.select_layer(None);
        ui.ctx().request_repaint();
    } else if state.is_multi() {
        timeline::draw_footer(ui, state, panel);
    } else if !state.inspector_open {
        let c = panel.right_bottom() - Vec2::splat(36.);
        let add = ui.interact(
            Rect::from_center_size(c, Vec2::splat(50.)),
            ui.scope_id().with("add"),
            Sense::click(),
        );
        paint.circle_filled(c, 23., p.panel);
        paint.circle_stroke(c, 22., Stroke::new(1.8, p.accent));
        for v in [Vec2::X, Vec2::Y] {
            paint.line_segment([c - v * 10., c + v * 10.], Stroke::new(2., p.accent));
        }
        if add.on_hover_text("Add layer").clicked() {
            state.tab = InspectorTab::Add;
            state.inspector_open = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::LayerKind;
    use egui::{Color32, Event};
    use exoalight_shared::project::{FrameRate, Project};

    fn tracks() -> EditorState {
        let mut project = Project::new(
            "scroll",
            "Mobile",
            720,
            720,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        project.duration_frames = 480;
        let mut state = EditorState::new(project, None);
        for index in (0..12).rev() {
            state.add_layer(
                LayerKind::Shape,
                &format!("Row {index}"),
                "Rectangle",
                Color32::WHITE,
            );
            state.layers[0].name = format!("Row {index}");
            state.layers[0].end_sec = 10.;
        }
        state.seek(2.);
        state
    }

    fn frame(
        ctx: &egui::Context,
        state: &mut EditorState,
        height: f32,
        events: Vec<Event>,
    ) -> Vec<String> {
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(390., height))),
                events,
                ..Default::default()
            },
            |ui| transport(ui, state),
        );
        let mut labels = Vec::new();
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                if shape.clip_rect.contains(t.pos + t.galley.size() * 0.5) {
                    labels.push(t.galley.text().to_owned());
                }
            }
        }
        output.drop_without_applying_deltas();
        labels
    }

    fn swipe(ctx: &egui::Context, state: &mut EditorState, start: Pos2, end: Pos2) -> Vec<String> {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            ctx,
            state,
            144.,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        for step in 1..=4 {
            frame(
                ctx,
                state,
                144.,
                vec![Event::PointerMoved(start.lerp(end, step as f32 / 4.))],
            );
        }
        frame(ctx, state, 144., vec![button(end, false)]);
        frame(ctx, state, 144., vec![])
    }

    #[test]
    fn mobile_vertical_swipes_scroll_without_retiming_or_selecting() {
        let mut state = tracks();
        state.inspector_open = false; // Swipe in the full multi-row timeline.
        let selected = state.selected_layer.clone();
        let history = state.undo_stack.len();
        for x in [210., 22., 46., 95.] {
            // At frame zero, x=95 is between the thumbnails and the clips.
            state.seek(if x == 95. { 0. } else { 1. });
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            frame(&ctx, &mut state, 144., vec![]);
            let labels = frame(&ctx, &mut state, 144., vec![]);
            assert!(labels.iter().any(|s| s == "Row 0"), "{labels:?}");
            let labels = swipe(&ctx, &mut state, Pos2::new(x, 119.), Pos2::new(x + 7., 42.));
            assert_eq!(state.undo_stack.len(), history);
            assert_eq!(state.selected_layer, selected);
            assert!(state.layers.iter().all(|l| l.visible && l.start_sec == 0.));
            assert!(labels.iter().any(|s| s == "Row 4"), "{x} {labels:?}");
        }
    }

    #[test]
    fn mobile_grip_drag_commits_once_on_release_and_cancels_on_pointer_loss() {
        for cancel in [false, true] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut state = tracks();
            state.select_layer(None);
            let history = state.undo_stack.len();
            let order = |s: &EditorState| s.layers.iter().map(|l| l.id.clone()).collect::<Vec<_>>();
            let before = order(&state);
            let start = Pos2::new(377., 96.);
            let end = start + Vec2::Y * timeline::ROW_STRIDE;
            let button = |pos, pressed| Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            frame(&ctx, &mut state, 256., vec![]);
            frame(
                &ctx,
                &mut state,
                256.,
                vec![Event::PointerMoved(start), button(start, true)],
            );
            frame(&ctx, &mut state, 256., vec![Event::PointerMoved(end)]);
            assert_eq!(state.timeline_reorder_drag.as_ref(), Some(&before[0]));
            assert_eq!(state.timeline_reorder_target, Some(1));
            assert_eq!(order(&state), before);
            assert_eq!(state.undo_stack.len(), history);

            let mut events = vec![Event::PointerGone];
            if !cancel {
                events.insert(0, button(end, false));
            }
            frame(&ctx, &mut state, 256., events);
            assert!(!state.holding_track());
            assert!(state.timeline_reorder_target.is_none());
            if !cancel {
                assert_eq!(state.layers[1].id, before[0]);
                assert_eq!(state.undo_stack.len(), history + 1);
                state.undo();
            }
            assert_eq!(order(&state), before);
            assert!(state.selected_layer.is_none());
            assert_eq!(state.undo_stack.len(), history);
        }
    }

    #[test]
    fn touch_sweep_scrolls_past_visible_tracks_and_keeps_position_after_release() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut state = tracks();
        state.seek(1.);
        state.select_layer(None);
        let history = state.undo_stack.len();
        let start = Pos2::new(44., 90.);
        let edge = Pos2::new(44., 206.);
        let touch = |pos, phase| Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(1),
            phase,
            pos,
            force: None,
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &mut state, 256., vec![]);
        frame(&ctx, &mut state, 256., vec![]);
        frame(
            &ctx,
            &mut state,
            256.,
            vec![
                touch(start, egui::TouchPhase::Start),
                Event::PointerMoved(start),
                button(start, true),
            ],
        );
        for _ in 0..30 {
            frame(&ctx, &mut state, 256., vec![]);
        }
        assert!(state.is_multi());
        assert_eq!(state.selected_ids.len(), 1);
        frame(
            &ctx,
            &mut state,
            256.,
            vec![
                touch(edge, egui::TouchPhase::Move),
                Event::PointerMoved(edge),
            ],
        );
        for _ in 0..40 {
            frame(&ctx, &mut state, 256., vec![]);
        }
        frame(
            &ctx,
            &mut state,
            256.,
            vec![
                touch(edge, egui::TouchPhase::End),
                button(edge, false),
                Event::PointerGone,
            ],
        );
        let labels = frame(&ctx, &mut state, 256., vec![]);
        assert!(!state.holding_track());
        assert!(state.selected_ids.len() >= 8);
        assert!(state
            .layers
            .iter()
            .zip(&state.selected_ids)
            .all(|(l, id)| l.id == *id));
        let last = format!("Row {}", state.selected_ids.len() - 1);
        assert!(
            labels.contains(&last) && !labels.iter().any(|s| s == "Row 0"),
            "{labels:?}"
        );
        assert_eq!(state.undo_stack.len(), history);
        assert_eq!(state.playhead_sec, 1.);
    }

    #[test]
    fn swipe_empty_tracks_and_row_gaps_scrubs_without_changing_layers() {
        for (y, x) in [(131., 230.), (83., 135.)] {
            let mut state = tracks();
            state.select_layer(None);
            state.layers.truncate(1);
            state.layers[0].start_sec = 3.;
            let history = state.undo_stack.len();
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            frame(&ctx, &mut state, 144., vec![]);
            frame(&ctx, &mut state, 144., vec![]);
            let a = Pos2::new(x, y);
            let b = Pos2::new(x - 390. / 3.6, y - 3.);
            swipe(&ctx, &mut state, a, b);
            assert_eq!(state.frame(state.playhead_sec), 90);
            swipe(&ctx, &mut state, b, a);
            assert_eq!(state.frame(state.playhead_sec), 60);
            assert_eq!(state.layers[0].start_sec, 3.);
            assert!(state.selected_layer.is_none());
            assert_eq!(state.undo_stack.len(), history);
        }
    }

    #[test]
    fn mobile_ruler_and_clip_swipes_have_distinct_timing_and_history() {
        let mut state = tracks();
        state.inspector_open = false; // Swipe in the full multi-row timeline.
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let history = state.undo_stack.len();
        frame(&ctx, &mut state, 144., vec![]);
        frame(&ctx, &mut state, 144., vec![]);
        let a = Pos2::new(230., 55.);
        let b = Pos2::new(230. - 390. / 3.6, 55.);
        swipe(&ctx, &mut state, a, b);
        assert!((state.playhead_sec - 3.).abs() < 0.001);
        swipe(&ctx, &mut state, b, a);
        assert!((state.playhead_sec - 2.).abs() < 0.001);
        assert_eq!(state.undo_stack.len(), history);
        swipe(
            &ctx,
            &mut state,
            Pos2::new(150., 122.),
            Pos2::new(150. + 390. / 3.6, 125.),
        );
        assert!((state.layers[1].start_sec - 1.).abs() < 0.001);
        assert_eq!(state.undo_stack.len(), history + 1);
        state.undo();
        assert_eq!(state.layers[1].start_sec, 0.);
    }

    #[test]
    fn mobile_short_timeline_reveals_last_track_after_scroll_clamps() {
        let mut state = tracks();
        state.seek(1.);
        state.select_layer(Some(state.layers.last().unwrap().id.clone()));
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for height in [102., 162., 102.] {
            for _ in 0..3 {
                frame(&ctx, &mut state, height, vec![]);
            }
            let labels = frame(&ctx, &mut state, height, vec![]);
            assert!(labels.iter().any(|s| s == "Row 11"), "{height} {labels:?}");
        }
    }

    #[test]
    fn fast_phone_swipes_use_final_touch_and_track_subframes_without_retiming() {
        for y in [53., 134.] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut state = tracks();
            state.select_layer(None);
            state.layers.truncate(1);
            state.seek_frame(10);
            let history = state.undo_stack.len();
            let a = Pos2::new(235., y);
            let b = a - Vec2::X * ((390. / 3.6) * 20. / 30.);
            let press = |pos, pressed| Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            frame(&ctx, &mut state, 144., vec![]);
            frame(&ctx, &mut state, 144., vec![]);
            frame(
                &ctx,
                &mut state,
                144.,
                vec![Event::PointerMoved(a), press(a, true)],
            );
            for step in 10..=60 {
                let pos = a - Vec2::X * step as f32;
                frame(&ctx, &mut state, 144., vec![Event::PointerMoved(pos)]);
                let offset =
                    (state.playhead_sec + state.timeline_offset_sec - 10. / 30.) * (390. / 3.6);
                assert!((offset - step as f32).abs() < 0.001, "{offset} at {step}");
            }
            frame(
                &ctx,
                &mut state,
                144.,
                vec![press(b, false), Event::PointerGone],
            );
            assert_eq!(state.frame(state.playhead_sec), 30);
            assert_eq!(state.timeline_offset_sec, 0.);
            frame(
                &ctx,
                &mut state,
                144.,
                vec![Event::PointerMoved(b), press(b, true)],
            );
            frame(
                &ctx,
                &mut state,
                144.,
                vec![Event::PointerMoved(a), press(a, false), Event::PointerGone],
            );
            assert_eq!(state.frame(state.playhead_sec), 10);
            assert_eq!(state.layers[0].start_sec, 0.);
            assert_eq!(state.undo_stack.len(), history);
        }
    }

    #[test]
    fn phone_ruler_stops_at_content_and_clip_name_moves_with_bar() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut state = tracks();
        state.select_layer(None);
        state.layers.truncate(1);
        state.layers[0].end_sec = 2.;
        let rate = 390. / 3.6;
        for frame in [18, 27, 54] {
            state.seek_frame(frame);
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(390., 220.))),
                    ..Default::default()
                },
                |ui| transport(ui, &mut state),
            );
            let mut ticks = Vec::new();
            let mut label = None;
            for element in &out.shapes {
                match &element.shape {
                    egui::Shape::LineSegment { points, .. }
                        if points[0].y == 46. && points[1].y <= 63. && points[1].y > 46. =>
                    {
                        ticks.push(points[0].x)
                    }
                    egui::Shape::Text(t) if t.galley.text() == "Row 0" => {
                        label = Some((t.pos.x, element.clip_rect.left()))
                    }
                    _ => {}
                }
            }
            out.drop_without_applying_deltas();
            let start = 195. - rate * frame as f32 / 30.;
            assert!((ticks[0] - start).abs() < 0.01);
            assert!((ticks.last().unwrap() - start - rate * 2.).abs() < 0.01);
            assert_eq!(ticks.len(), 61);
            let (x, clip) = label.unwrap();
            assert!((x - start - 14.).abs() < 1.);
            assert!(clip >= 62.);
        }
    }
}
