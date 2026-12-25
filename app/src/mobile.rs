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
        0.32
    } else {
        0.296
    };
    let panel = if dock {
        (h * desired)
            .clamp(min_tools, if add { 320. } else { 286. })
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

pub fn workspace(ui: &mut egui::Ui, state: &mut EditorState) {
    let area = ui.available_rect_before_wrap();
    let dock = state.inspector_open && !state.is_multi();
    if crate::text_tool::editing(state) {
        if ui.input(|i| {
            i.pointer.any_pressed() || (!i.pointer.any_down() && !i.pointer.any_released())
        }) {
            state.inspector_drag_recorded = false;
        }
        crate::text_tool::phone(ui, state);
        return;
    }
    if dock && state.tab == InspectorTab::Browser {
        inspector::draw(ui, state);
        return;
    }
    let (mut stage, mut tracks, tools) = layout(area, state);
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
    let mut section = |id, rect: Rect, draw: fn(&mut egui::Ui, &mut EditorState)| {
        ui.scope_builder(egui::UiBuilder::new().id_salt(id).max_rect(rect), |ui| {
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            draw(ui, state);
        });
    };
    section("tracks", tracks, transport);
    section("preview", stage, viewport::draw);
    if dock && !expanding {
        section("tools", tools, inspector::draw);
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
        (Icon::Start, "Start", true),
        (play, "Play / Pause", true),
        (Icon::End, "End", true),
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
                2 => state.seek(0.),
                3 => state.playing = !state.playing,
                4 => state.seek(state.duration_sec),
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
                    32.
                },
        ),
    );
    let pixels_per_sec = (panel.width() / 5.).clamp(45., 100.);
    let scrub = ui.interact(ruler, ui.scope_id().with("scrub"), Sense::click_and_drag());
    let badge = Rect::from_center_size(ruler.center() + Vec2::new(0., 6.), Vec2::new(69., 17.));
    // The empty area below the tick marks is also a dismissal target in
    // Layer Actions. Dragging anywhere on the ruler still scrubs.
    let tick_height = 11.;
    let dismiss_ruler = state.tab == InspectorTab::LayerActions
        && scrub.clicked()
        && can_dismiss_panel(ui, state)
        && scrub
            .interact_pointer_pos()
            .is_some_and(|pos| pos.y > ruler.top() + tick_height && !badge.contains(pos));
    timeline::scrub_ruler(ui, state, &scrub, badge, pixels_per_sec, dismiss_ruler);
    let bottom = panel.bottom() - if state.is_multi() { 44. } else { 0. };
    let mut body = Rect::from_min_max(ruler.left_bottom(), Pos2::new(panel.right(), bottom));
    let surface = timeline::track_surface(ui, state, body, pixels_per_sec);
    let start = center - state.playhead_sec * pixels_per_sec;
    let ticks = pixels_per_sec / 10.;
    for i in 0..=(bar.width() / ticks) as i32 + 1 {
        let x = bar.left() + (start - bar.left()).rem_euclid(ticks) + i as f32 * ticks;
        let major = ((x - start) / ticks).round() as i32 % 5 == 0;
        paint.vline(
            x,
            ruler.top()..=ruler.top() + if major { tick_height } else { 5. },
            Stroke::new(1., p.text_dim),
        );
    }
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
        theme::font_mono_semibold(12.),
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
            state.seek(if x == 95. { 0. } else { 2. });
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            frame(&ctx, &mut state, 144., vec![]);
            let labels = frame(&ctx, &mut state, 144., vec![]);
            assert!(labels.iter().any(|s| s == "Row 0"), "{labels:?}");
            let labels = swipe(&ctx, &mut state, Pos2::new(x, 111.), Pos2::new(x + 7., 57.));
            assert_eq!(state.undo_stack.len(), history);
            assert_eq!(state.selected_layer, selected);
            assert!(state.layers.iter().all(|l| l.visible && l.start_sec == 0.));
            assert!(labels.iter().any(|s| s == "Row 4"), "{x} {labels:?}");
        }
    }

    #[test]
    fn touch_sweep_scrolls_past_visible_tracks_and_keeps_position_after_release() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut state = tracks();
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
        assert_eq!(state.playhead_sec, 2.);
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
            let b = Pos2::new(x - 78., y - 3.);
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
        let b = Pos2::new(152., 55.);
        swipe(&ctx, &mut state, a, b);
        assert!((state.playhead_sec - 3.).abs() < 0.001);
        swipe(&ctx, &mut state, b, a);
        assert!((state.playhead_sec - 2.).abs() < 0.001);
        assert_eq!(state.undo_stack.len(), history);
        swipe(
            &ctx,
            &mut state,
            Pos2::new(150., 111.),
            Pos2::new(228., 114.),
        );
        assert!((state.layers[1].start_sec - 1.).abs() < 0.001);
        assert_eq!(state.undo_stack.len(), history + 1);
        state.undo();
        assert_eq!(state.layers[1].start_sec, 0.);
    }

    #[test]
    fn mobile_short_timeline_reveals_last_track_after_scroll_clamps() {
        let mut state = tracks();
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
}
