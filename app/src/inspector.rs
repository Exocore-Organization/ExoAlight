pub(crate) mod compact;
pub(crate) mod effect_browser;
pub(crate) mod effect_panel;
use crate::state::{
    fill_preview_key, AddSubTab, BlendMode, BorderPosition, BorderShadowEasing,
    BorderShadowKeyframe, BorderShadowTab, DrawTool, EditorState, FillMediaFit, FillMode,
    GradientStop, GradientType, InspectorTab, Layer, LayerKind, OpacityKeyframe, ScalarKeyframe,
    StrokeCap, StrokeJoin, StrokeTrimTarget, TransformKeyframe, TransformSubTab,
};
use crate::theme;
use crate::widgets::{self, Icon};
use eframe::egui::{self, Align, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use exoalight_shared::project::Effect;
use image::{DynamicImage, Rgba, RgbaImage};
use std::collections::BTreeMap;

pub fn draw(ui: &mut egui::Ui, state: &mut EditorState) {
    let palette = theme::palette();
    let panel_rect = ui.available_rect_before_wrap();
    if ui.input(|i| i.pointer.any_pressed() || (!i.pointer.any_down() && !i.pointer.any_released()))
    {
        state.inspector_drag_recorded = false;
    }
    let effects_view = matches!(state.tab, InspectorTab::Effects | InspectorTab::Browser);
    ui.painter_at(panel_rect).rect_filled(
        panel_rect,
        0.0,
        if effects_view {
            palette.effect_panel
        } else {
            palette.panel
        },
    );
    let mobile = crate::mobile::stacked(ui.ctx().content_rect().size());
    if !mobile {
        let title = panel_title(state);
        let back_visible = matches!(
            state.tab,
            InspectorTab::ColorFill
                | InspectorTab::BorderShadow
                | InspectorTab::Blending
                | InspectorTab::EditShape
                | InspectorTab::Speed
                | InspectorTab::Audio
                | InspectorTab::Effects
                | InspectorTab::Browser
                | InspectorTab::Transform
                | InspectorTab::Info
                | InspectorTab::Camera
                | InspectorTab::Drawing
                | InspectorTab::Presets
                | InspectorTab::Add
        );
        let header_height = 42.0;
        let (header_rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), header_height),
            Sense::hover(),
        );
        ui.painter().rect_filled(
            header_rect,
            0.0,
            if effects_view {
                palette.effect_header
            } else {
                palette.header
            },
        );
        let title_size = 13.0;
        ui.painter().text(
            header_rect.center(),
            Align2::CENTER_CENTER,
            title,
            egui::FontId::proportional(title_size),
            palette.text,
        );
        if back_visible {
            let back_rect = Rect::from_min_size(
                Pos2::new(header_rect.left() + 8.0, header_rect.center().y - 14.0),
                Vec2::splat(28.0),
            );
            let response = ui.interact(
                back_rect,
                ui.make_persistent_id("inspector-header-back"),
                Sense::click(),
            );
            if response.hovered() {
                ui.painter().rect_filled(
                    back_rect,
                    6.0,
                    if effects_view {
                        palette.effect_surface
                    } else {
                        palette.surface_hover
                    },
                );
            }
            widgets::paint_icon(
                ui.painter(),
                Icon::ArrowLeft,
                back_rect.shrink(5.0),
                if response.hovered() {
                    palette.text
                } else {
                    palette.text_muted
                },
            );
            if response.on_hover_text("Back").clicked() {
                if state.tab == InspectorTab::Transform && state.transform_curve_open {
                    state.transform_curve_open = false;
                } else if state.editing_keys() {
                    state.key_selection = None;
                } else if state.tab == InspectorTab::Browser {
                    crate::mobile::back(state);
                } else {
                    state.tab = match state.tab {
                        InspectorTab::Browser => InspectorTab::Effects,
                        InspectorTab::ColorFill
                        | InspectorTab::BorderShadow
                        | InspectorTab::Blending
                        | InspectorTab::EditShape
                        | InspectorTab::Speed
                        | InspectorTab::Audio
                        | InspectorTab::Effects
                        | InspectorTab::Transform => InspectorTab::LayerActions,
                        _ => InspectorTab::LayerActions,
                    };
                }
            }
        }
        ui.painter().line_segment(
            [
                Pos2::new(panel_rect.left(), panel_rect.top() + header_height),
                Pos2::new(panel_rect.right(), panel_rect.top() + header_height),
            ],
            Stroke::new(
                1.0,
                if effects_view {
                    palette.effect_border
                } else {
                    palette.border
                },
            ),
        );
        ui.painter().line_segment(
            [panel_rect.left_top(), panel_rect.left_bottom()],
            Stroke::new(
                1.0,
                if effects_view {
                    palette.effect_border
                } else {
                    palette.border
                },
            ),
        );
    }
    if crate::vector::editing(state) {
        if !mobile {
            let r = Rect::from_min_size(
                panel_rect.right_top() + Vec2::new(-70., 5.),
                Vec2::new(66., 32.),
            );
            crate::vector::header(ui, state, r);
        }
        crate::vector::panel(ui, state);
        return;
    }
    if state.tab == InspectorTab::Effects && effect_panel::draw(ui, state) {
        return;
    }
    if mobile && compact::draw(ui, state) {
        return;
    }
    let sheet_area = ui.available_rect_before_wrap();
    let sheet = state.tab == InspectorTab::Browser && state.effect_detail.is_some();
    ui.spacing_mut().scroll.bar_width = 5.0;
    ui.spacing_mut().scroll.floating_width = 4.0;
    ui.spacing_mut().scroll.floating_allocated_width = 4.0;
    ui.spacing_mut().scroll.dormant_handle_opacity = 0.55;
    egui::ScrollArea::vertical()
        .id_salt((
            "inspector-content",
            state.editing_keys(),
            state.expanded_effect.as_deref(),
            state.add_tab as u8,
            state.tab as u8,
            state.effect_browser_category.as_deref(),
            state.effect_favorites_only,
        ))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if sheet {
                ui.disable();
                ui.set_opacity(1.0);
            }
            egui::Frame::NONE
                .inner_margin(egui::Margin {
                    left: if mobile { 8 } else { 14 },
                    right: if mobile { 8 } else { 14 },
                    top: 0,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    ui.add_space(if mobile { 6. } else { 12. });
                    match state.tab {
                        InspectorTab::LayerActions => layer_actions(ui, state),
                        InspectorTab::ColorFill => color_fill(ui, state),
                        InspectorTab::BorderShadow => border_shadow(ui, state),
                        InspectorTab::Blending => blending(ui, state),
                        InspectorTab::EditShape => edit_shape(ui, state),
                        InspectorTab::Speed => speed(ui, state),
                        InspectorTab::Audio => audio(ui, state),
                        InspectorTab::Presets => presets(ui, state),
                        InspectorTab::Camera => camera(ui, state),
                        InspectorTab::Effects => effects(ui, state),
                        InspectorTab::Browser => browser(ui, state),
                        InspectorTab::Info => layer_info(ui, state),
                        InspectorTab::Add => add_layer(ui, state),
                        InspectorTab::Drawing => drawing(ui, state),
                        InspectorTab::Transform => transform(ui, state),
                    }
                    if !mobile || state.tab != InspectorTab::Transform {
                        ui.add_space(18.0);
                    }
                });
        });
    if sheet {
        effect_browser::sheet(ui, state, sheet_area);
    }
}

pub(crate) fn panel_title(state: &EditorState) -> &str {
    if crate::vector::editing(state) {
        return "Edit Points";
    }
    if state.tab == InspectorTab::Transform && state.transform_curve_open {
        return "Easing Curve";
    }
    if state.tab == InspectorTab::EditShape
        && state.selected().is_some_and(|l| l.kind == LayerKind::Text)
    {
        return "Edit Text";
    }
    if state.tab == InspectorTab::Add {
        return match state.add_tab {
            AddSubTab::Shape => "Shape",
            AddSubTab::Object => "Object",
            AddSubTab::Media => "Media",
            AddSubTab::Template => "Template",
            AddSubTab::Audio => "Audio",
        };
    }
    if state.editing_keys() {
        return "Edit Keyframes";
    }
    if state.tab == InspectorTab::Browser {
        state
            .effect_browser_category
            .as_deref()
            .and_then(effect_category_label)
            .unwrap_or("Effect Browser")
    } else {
        title(state.tab)
    }
}

fn title(tab: InspectorTab) -> &'static str {
    match tab {
        InspectorTab::Info => "Layer Info",
        InspectorTab::LayerActions => "Layer Actions",
        InspectorTab::ColorFill => "Color & Fill",
        InspectorTab::BorderShadow => "Border & Shadow",
        InspectorTab::Blending => "Blending & Opacity",
        InspectorTab::EditShape => "Edit Shape",
        InspectorTab::Speed => "Time Remapping",
        InspectorTab::Audio => "Audio Volume",
        InspectorTab::Presets => "Presets",
        InspectorTab::Effects => "Effects",
        InspectorTab::Camera => "Camera Options",
        InspectorTab::Transform => "Move & Transform",
        InspectorTab::Drawing => "Drawing",
        InspectorTab::Browser => "Effect Browser",
        InspectorTab::Add => "Add Layer",
    }
}

pub fn open_curve(state: &mut EditorState) {
    if state.selected().is_none() {
        return;
    }
    state.inspector_open = true;
    match state.tab {
        InspectorTab::Speed => state.speed_curve_open = !state.speed_curve_open,
        InspectorTab::Audio => state.audio_curve_open = !state.audio_curve_open,
        InspectorTab::Blending => state.blending_curve_open = !state.blending_curve_open,
        InspectorTab::BorderShadow => {
            state.border_shadow_curve_open = !state.border_shadow_curve_open
        }
        InspectorTab::EditShape => state.shape_curve_open = !state.shape_curve_open,
        _ => {
            state.transform_curve_open =
                state.tab != InspectorTab::Transform || !state.transform_curve_open;
            state.tab = InspectorTab::Transform;
        }
    }
}
pub fn keyframe(state: &mut EditorState) {
    if crate::vector::editing(state) {
        crate::vector::toggle_key(state);
        return;
    }
    if state.selected().is_none() {
        return;
    }
    state.key_selection = None;
    let time = state.playhead_sec;
    let channel = state.transform_channel;
    let fps = state.fps();
    state.record_history();
    if let Some(layer) = state.selected_mut() {
        toggle_transform_keyframe(layer, time, channel, fps);
    }
    state.dirty = true;
    state.inspector_open = true;
    state.tab = InspectorTab::Transform;
}
fn layer_info(ui: &mut egui::Ui, state: &EditorState) {
    let Some(layer) = state.selected() else {
        ui.label("Select a layer in the timeline.");
        return;
    };
    let fps = state.project.frame_rate;
    for (label, value) in [
        ("Layer name", layer.name.clone()),
        ("Fill Mode", format!("{:?}", layer.fill_mode)),
        (
            "Resolution",
            format!("{} × {}", state.project.width, state.project.height),
        ),
        (
            "Frame Rate",
            format!(
                "{:.2} fps",
                fps.numerator as f32 / fps.denominator.max(1) as f32
            ),
        ),
    ] {
        ui.label(
            egui::RichText::new(label)
                .small()
                .color(theme::palette().text_muted),
        );
        ui.label(
            egui::RichText::new(value)
                .font(theme::font_semibold(13.))
                .color(theme::palette().text),
        );
        ui.add_space(8.0);
    }
}

fn action_icon_button(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
    ui.painter().rect_filled(
        rect,
        8.0,
        if response.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        },
    );
    ui.painter().rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    widgets::paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
        palette.text,
    );
    response.on_hover_text(label)
}

fn action_category_button(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::click());
    ui.painter().rect_filled(
        rect,
        8.0,
        if response.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        },
    );
    ui.painter().rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    widgets::paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + 19.5),
            Vec2::splat(19.0),
        ),
        palette.text,
    );
    ui.painter().text(
        Pos2::new(rect.center().x, rect.top() + 35.0),
        Align2::CENTER_TOP,
        label,
        theme::font_medium((rect.width() * 0.14).clamp(8.4, 10.5)),
        palette.text,
    );
    response.on_hover_text(label.replace('\n', " "))
}

// Outside the clip the two relevant operations replace trim/split/trim.
#[derive(Clone, Copy)]
enum TimingButton {
    Speed,
    Audio,
    Split,
    Trim(bool),
    Move(bool),
}

impl TimingButton {
    fn row(state: &EditorState) -> &'static [Self] {
        use TimingButton::*;
        if let Some(layer) = state.selected() {
            let at = state.frame(state.playhead_sec);
            if at < state.frame(layer.start_sec) {
                return &[Speed, Move(true), Trim(true), Audio];
            }
            if at >= state.frame(layer.end_sec) {
                return &[Speed, Trim(false), Move(false), Audio];
            }
        }
        &[Speed, Trim(true), Split, Trim(false), Audio]
    }
    fn appearance(self, muted: bool) -> (Icon, &'static str) {
        match self {
            Self::Speed => (Icon::Speed, "Speed"),
            Self::Audio => (Icon::Audio, if muted { "Muted" } else { "Audio" }),
            Self::Split => (Icon::Split, "Split"),
            Self::Trim(true) => (Icon::TrimLeft, "Trim start to playhead"),
            Self::Trim(false) => (Icon::TrimRight, "Trim end to playhead"),
            Self::Move(true) => (Icon::Extend(true), "Move start to playhead"),
            Self::Move(false) => (Icon::Extend(false), "Move end to playhead"),
        }
    }
    fn apply(self, state: &mut EditorState) {
        match self {
            Self::Speed => state.tab = InspectorTab::Speed,
            Self::Audio => state.tab = InspectorTab::Audio,
            Self::Split => state.split_at_playhead(),
            Self::Trim(left) => state.trim_selected_to_playhead(left),
            Self::Move(left) => state.align_to_playhead(left, true),
        }
    }
}

fn layer_actions(ui: &mut egui::Ui, state: &mut EditorState) {
    let Some(layer) = state.selected() else {
        ui.label("Select a layer in the timeline to see its editing tools.");
        return;
    };
    let audio = crate::audio::is_audio(layer);
    let selected_is_group = layer.is_group;
    let vector = layer.vector.is_some();
    let text_layer = layer.kind == LayerKind::Text;
    let mobile = crate::mobile::stacked(ui.ctx().content_rect().size());
    let camera = layer.kind == LayerKind::Camera;
    let muted = layer.muted_audio;
    if camera && ui.button("Camera Options").clicked() {
        state.tab = InspectorTab::Camera;
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 6.4;
        let row = TimingButton::row(state);
        ui.columns(row.len(), |columns| {
            for (index, button) in row.iter().enumerate() {
                let (icon, label) = button.appearance(muted);
                let action = action_icon_button(&mut columns[index], icon, label);
                if index == 0 && !mobile {
                    widgets::badge(
                        columns[index].painter(),
                        action.rect.right_top() + Vec2::new(-9.0, 3.0),
                        "NEW",
                    );
                }
                if action.clicked() {
                    button.apply(state);
                    state.inspector_open = true;
                }
            }
        });
    });
    if audio {
        ui.add_space(6.);
        if action_category_button(ui, Icon::Star, "Presets").clicked() {
            state.tab = InspectorTab::Presets;
        }
        return;
    }
    ui.add_space(4.2);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        ui.columns(3, |columns| {
            for (index, (label, tab)) in [
                ("Color &\nFill", InspectorTab::ColorFill),
                ("Border &\nShadow", InspectorTab::BorderShadow),
                ("Blending &\nOpacity", InspectorTab::Blending),
            ]
            .into_iter()
            .enumerate()
            {
                let icon = match index {
                    0 => Icon::ColorFill,
                    1 => Icon::BorderShadow,
                    _ => Icon::Blend,
                };
                if action_category_button(&mut columns[index], icon, label).clicked() {
                    state.tab = tab;
                    state.inspector_open = true;
                }
            }
        });
    });
    ui.add_space(4.2);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        ui.columns(4, |columns| {
            for (index, (icon, label, tab)) in [
                (
                    Icon::Transform,
                    "Move &\nTransform",
                    InspectorTab::Transform,
                ),
                (
                    Icon::EditShape,
                    if selected_is_group {
                        "Edit\nGroup"
                    } else if vector {
                        "Edit\nPoints"
                    } else if text_layer {
                        "Edit\nText"
                    } else {
                        "Edit\nShape"
                    },
                    InspectorTab::EditShape,
                ),
                (Icon::Star, "Presets", InspectorTab::Presets),
                (Icon::Effects, "Effects", InspectorTab::Effects),
            ]
            .into_iter()
            .enumerate()
            {
                let action = action_category_button(&mut columns[index], icon, label);
                if index == 2 && !mobile {
                    widgets::badge(
                        columns[index].painter(),
                        action.rect.right_top() + Vec2::new(-9.0, 3.0),
                        "NEW",
                    );
                }
                if action.clicked() {
                    if selected_is_group && tab == InspectorTab::EditShape {
                        let _ = state.enter_selected_group();
                    } else {
                        state.tab = tab;
                    }
                    state.inspector_open = true;
                }
            }
        });
    });
}

fn color_fill(ui: &mut egui::Ui, state: &mut EditorState) {
    let Some(_) = state.selected() else {
        ui.label("Select a layer in the timeline first.");
        return;
    };

    ensure_pattern_previews(ui.ctx(), state);
    let pattern_previews = BUILTIN_PATTERNS.map(|key| {
        state
            .image_previews
            .get(key)
            .map(|(texture, _)| texture.id())
    });
    let before = state.edit_snapshot(ui);
    let palette = theme::palette();
    let content_width = ui
        .available_width()
        .min(ui.max_rect().width())
        .clamp(160.0, 310.0);
    let mut sample = false;
    let mut status_message = None;
    let mut fill_changed = false;
    let mut open_media_picker = false;
    let mut selected_pattern = None;
    let Some(layer) = state.selected_mut() else {
        return;
    };
    let original_color = Color32::from_rgba_unmultiplied(
        layer.color[0],
        layer.color[1],
        layer.color[2],
        layer.color[3],
    );
    let original_mode = layer.fill_mode;
    let mut selected_color = original_color;

    let (tabs_rect, _) = ui.allocate_exact_size(Vec2::new(content_width, 46.0), Sense::hover());
    ui.painter().rect_filled(tabs_rect, 8.0, palette.surface);
    ui.painter().rect_stroke(
        tabs_rect,
        8.0,
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    let labels = [
        "None / Clear Fill",
        "Solid Color",
        "Gradient",
        "Media / Pattern Fill",
    ];
    let gap = 4.0;
    let tab_width = (tabs_rect.width() - 10.0 - gap * 3.0) / 4.0;
    for (index, label) in labels.into_iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(
                tabs_rect.left() + 5.0 + index as f32 * (tab_width + gap),
                tabs_rect.top() + 5.0,
            ),
            Vec2::new(tab_width, 36.0),
        );
        let response = ui.interact(
            rect,
            ui.make_persistent_id(("color-fill-tab", index)),
            Sense::click(),
        );
        let active = matches!(
            (index, layer.fill_mode),
            (0, FillMode::None)
                | (1, FillMode::Solid)
                | (2, FillMode::Gradient)
                | (3, FillMode::Media)
        );
        if active {
            ui.painter().rect_filled(rect, 6.0, palette.nav_active_bg);
            ui.painter().rect_stroke(
                rect,
                6.0,
                Stroke::new(1.0, palette.accent_dark),
                egui::StrokeKind::Inside,
            );
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 6.0, palette.surface_hover);
        }
        let icon_color = if active {
            palette.accent
        } else {
            palette.text_muted
        };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(19.0));
        match index {
            0 => {
                ui.painter().circle_stroke(
                    icon_rect.center(),
                    icon_rect.width() * (8.0 / 24.0),
                    Stroke::new(2.0, icon_color),
                );
                ui.painter().line_segment(
                    [
                        icon_rect.center() + Vec2::new(-4.35, 4.35),
                        icon_rect.center() + Vec2::new(4.35, -4.35),
                    ],
                    Stroke::new(2.0, icon_color),
                );
            }
            1 => widgets::paint_icon(ui.painter(), Icon::ColorFill, icon_rect, icon_color),
            2 => {
                let gradient_rect = Rect::from_min_max(
                    Pos2::new(icon_rect.left() + 2.375, icon_rect.top() + 3.958),
                    Pos2::new(icon_rect.right() - 2.375, icon_rect.bottom() - 3.958),
                );
                let mut gradient = egui::Mesh::default();
                let faint = Color32::from_rgba_unmultiplied(
                    icon_color.r(),
                    icon_color.g(),
                    icon_color.b(),
                    38,
                );
                gradient.colored_vertex(gradient_rect.left_top(), faint);
                gradient.colored_vertex(gradient_rect.right_top(), icon_color);
                gradient.colored_vertex(gradient_rect.right_bottom(), icon_color);
                gradient.colored_vertex(gradient_rect.left_bottom(), faint);
                gradient.add_triangle(0, 1, 2);
                gradient.add_triangle(0, 2, 3);
                ui.painter().add(egui::Shape::mesh(gradient));
            }
            _ => {
                let media_rect = Rect::from_min_max(
                    Pos2::new(icon_rect.left() + 2.375, icon_rect.top() + 3.958),
                    Pos2::new(icon_rect.right() - 2.375, icon_rect.bottom() - 3.958),
                );
                ui.painter().rect_stroke(
                    media_rect,
                    1.6,
                    Stroke::new(1.425, icon_color),
                    egui::StrokeKind::Inside,
                );
                let star = [
                    (0.50, 0.25),
                    (0.56, 0.41),
                    (0.73, 0.43),
                    (0.60, 0.54),
                    (0.64, 0.72),
                    (0.50, 0.62),
                    (0.36, 0.72),
                    (0.40, 0.54),
                    (0.27, 0.43),
                    (0.44, 0.41),
                ]
                .map(|(x, y)| {
                    Pos2::new(
                        media_rect.left() + media_rect.width() * x,
                        media_rect.top() + media_rect.height() * y,
                    )
                });
                ui.painter().add(egui::Shape::convex_polygon(
                    star.to_vec(),
                    icon_color,
                    Stroke::NONE,
                ));
            }
        }
        if response.clicked() {
            match index {
                0 => layer.fill_mode = FillMode::None,
                1 => layer.fill_mode = FillMode::Solid,
                2 => layer.fill_mode = FillMode::Gradient,
                _ => layer.fill_mode = FillMode::Media,
            }
        }
        response.on_hover_text(label);
    }

    ui.add_space(12.0);
    if layer.fill_mode == FillMode::None {
        let (none_rect, _) =
            ui.allocate_exact_size(Vec2::new(content_width, 150.0), Sense::hover());
        ui.painter().rect_filled(none_rect, 10.0, palette.card);
        let dash = Stroke::new(1.0, palette.border_dashed);
        let mut x = none_rect.left() + 10.0;
        while x < none_rect.right() - 10.0 {
            let end = (x + 4.0).min(none_rect.right() - 10.0);
            ui.painter().line_segment(
                [
                    Pos2::new(x, none_rect.top() + 1.0),
                    Pos2::new(end, none_rect.top() + 1.0),
                ],
                dash,
            );
            ui.painter().line_segment(
                [
                    Pos2::new(x, none_rect.bottom() - 1.0),
                    Pos2::new(end, none_rect.bottom() - 1.0),
                ],
                dash,
            );
            x += 8.0;
        }
        let mut y = none_rect.top() + 10.0;
        while y < none_rect.bottom() - 10.0 {
            let end = (y + 4.0).min(none_rect.bottom() - 10.0);
            ui.painter().line_segment(
                [
                    Pos2::new(none_rect.left() + 1.0, y),
                    Pos2::new(none_rect.left() + 1.0, end),
                ],
                dash,
            );
            ui.painter().line_segment(
                [
                    Pos2::new(none_rect.right() - 1.0, y),
                    Pos2::new(none_rect.right() - 1.0, end),
                ],
                dash,
            );
            y += 8.0;
        }
        let icon_center = Pos2::new(none_rect.center().x, none_rect.top() + 45.0);
        ui.painter().circle_stroke(
            icon_center,
            12.75,
            Stroke::new(1.6, palette.text_muted.gamma_multiply(0.5)),
        );
        ui.painter().line_segment(
            [
                icon_center + Vec2::new(-9.5, 9.5),
                icon_center + Vec2::new(9.5, -9.5),
            ],
            Stroke::new(1.6, palette.text_muted.gamma_multiply(0.5)),
        );
        ui.painter().text(
            Pos2::new(none_rect.center().x, none_rect.top() + 77.0),
            Align2::CENTER_CENTER,
            "No fill applied to this layer.",
            egui::FontId::proportional(12.0),
            palette.text_muted,
        );
        let restore_rect = Rect::from_center_size(
            Pos2::new(none_rect.center().x, none_rect.top() + 107.0),
            Vec2::new(142.0, 30.0),
        );
        let restore_response = ui.interact(
            restore_rect,
            ui.make_persistent_id("color-fill-restore-solid"),
            Sense::click(),
        );
        ui.painter().rect_filled(
            restore_rect,
            6.0,
            if restore_response.hovered() {
                palette.surface_hover
            } else {
                palette.surface
            },
        );
        ui.painter().rect_stroke(
            restore_rect,
            6.0,
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            restore_rect.center(),
            Align2::CENTER_CENTER,
            "Restore Solid Color",
            egui::FontId::proportional(11.0),
            palette.text,
        );
        if restore_response.clicked() {
            layer.fill_mode = FillMode::Solid;
        }
    } else if layer.fill_mode == FillMode::Solid {
        let side_width = 38.0;
        let side_gap = 8.0;
        let color_width = (content_width - side_width - side_gap).max(56.0);
        let swatch_size = ((color_width - 16.0 - 24.0) / 7.0).max(8.0);
        let color_height = 30.0 + 14.0 + 2.0 * swatch_size + 4.0 + 2.0;
        let (solid_rect, _) =
            ui.allocate_exact_size(Vec2::new(content_width, 114.0), Sense::hover());
        let color_box_rect =
            Rect::from_min_size(solid_rect.min, Vec2::new(color_width, color_height));
        ui.painter()
            .rect_filled(color_box_rect, 8.0, palette.input_bg);
        ui.painter().rect_stroke(
            color_box_rect,
            8.0,
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        let header_rect = Rect::from_min_size(
            color_box_rect.min + Vec2::splat(1.0),
            Vec2::new(color_box_rect.width() - 2.0, 30.0),
        );
        let header_response = ui.interact(
            header_rect,
            ui.make_persistent_id("layer-color-header"),
            Sense::click(),
        );
        let [r, g, b, _] = selected_color.to_srgba_unmultiplied();
        let header_color = Color32::from_rgb(r, g, b);
        ui.painter().rect_filled(header_rect, 7.0, header_color);
        ui.painter().rect_filled(
            Rect::from_min_max(
                Pos2::new(header_rect.left(), header_rect.bottom() - 7.0),
                header_rect.right_bottom(),
            ),
            0.0,
            header_color,
        );
        let alpha_pct = (u16::from(selected_color.a()) * 100 + 127) / 255;
        ui.painter().text(
            header_rect.center(),
            Align2::CENTER_CENTER,
            format!("#{:02X}{:02X}{:02X} ({}%)", r, g, b, alpha_pct),
            egui::FontId::monospace(11.0),
            compact::contrast(header_color),
        );
        egui::Popup::menu(&header_response).show(|ui| {
            egui::color_picker::color_picker_color32(
                ui,
                &mut selected_color,
                egui::color_picker::Alpha::OnlyBlend,
            );
        });

        let origin = Pos2::new(color_box_rect.left() + 8., header_rect.bottom() + 7.);
        widgets::swatches(ui, origin, swatch_size, &mut selected_color);

        for (index, title) in ["Eyedropper", "Apply to Layer Fill", "Custom Color Picker"]
            .into_iter()
            .enumerate()
        {
            let button_rect = Rect::from_min_size(
                Pos2::new(
                    color_box_rect.right() + side_gap,
                    solid_rect.top() + index as f32 * 40.0,
                ),
                Vec2::new(side_width, 34.0),
            );
            let response = ui.interact(
                button_rect,
                ui.make_persistent_id(("layer-color-tool", index)),
                Sense::click(),
            );
            let active = index == 1;
            ui.painter().rect_filled(
                button_rect,
                7.0,
                if response.hovered() {
                    palette.surface_hover
                } else {
                    palette.surface
                },
            );
            ui.painter().rect_stroke(
                button_rect,
                7.0,
                Stroke::new(
                    1.0,
                    if active {
                        palette.accent_dark
                    } else {
                        palette.border
                    },
                ),
                egui::StrokeKind::Inside,
            );
            paint_color_fill_tool(
                ui.painter(),
                Rect::from_center_size(button_rect.center(), Vec2::splat(15.0)),
                index,
                if active {
                    palette.accent
                } else {
                    palette.text_muted
                },
            );
            if index == 2 {
                egui::Popup::menu(&response).show(|ui| {
                    egui::color_picker::color_picker_color32(
                        ui,
                        &mut selected_color,
                        egui::color_picker::Alpha::OnlyBlend,
                    );
                });
            }
            if response.clicked() {
                if index == 0 {
                    sample = true;
                } else if index == 1 {
                    status_message = Some("Fill target: Layer Fill".to_owned());
                }
            }
            response.on_hover_text(title);
        }

        ui.add_space(2.0);
        let (opacity_rect, _) =
            ui.allocate_exact_size(Vec2::new(content_width, 16.0), Sense::hover());
        ui.painter().text(
            Pos2::new(opacity_rect.left(), opacity_rect.center().y),
            Align2::LEFT_CENTER,
            "Opacity",
            egui::FontId::proportional(11.0),
            palette.text_muted,
        );
        let slider_rect = Rect::from_min_size(
            Pos2::new(opacity_rect.left() + 50.0, opacity_rect.center().y - 8.0),
            Vec2::new((content_width - 50.0 - 8.0 - 36.0).max(24.0), 16.0),
        );
        let slider_response = ui.interact(
            slider_rect,
            ui.make_persistent_id("layer-color-opacity"),
            Sense::click_and_drag(),
        );
        let mut opacity = f32::from(selected_color.a()) / 255.0;
        if slider_response.clicked() || slider_response.dragged() {
            if let Some(pointer) = slider_response.interact_pointer_pos() {
                opacity = ((pointer.x - slider_rect.left()) / slider_rect.width()).clamp(0.0, 1.0);
                selected_color =
                    Color32::from_rgba_unmultiplied(r, g, b, (opacity * 255.0).round() as u8);
            }
        }
        let track_rect =
            Rect::from_center_size(slider_rect.center(), Vec2::new(slider_rect.width(), 4.0));
        ui.painter().rect_filled(track_rect, 2.0, palette.border);
        let active_track = Rect::from_min_max(
            track_rect.min,
            Pos2::new(
                track_rect.left() + track_rect.width() * opacity,
                track_rect.bottom(),
            ),
        );
        ui.painter().rect_filled(active_track, 2.0, palette.accent);
        let thumb_center = Pos2::new(
            track_rect.left() + track_rect.width() * opacity,
            track_rect.center().y,
        );
        ui.painter().circle_filled(
            thumb_center,
            8.0,
            Color32::from_rgba_unmultiplied(0, 200, 150, 56),
        );
        ui.painter()
            .circle_filled(thumb_center, 6.0, palette.accent);
        ui.painter()
            .circle_stroke(thumb_center, 6.0, Stroke::new(2.0, palette.panel));
        ui.painter().text(
            Pos2::new(opacity_rect.right(), opacity_rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{:.0}%", opacity * 100.0),
            egui::FontId::monospace(11.0),
            palette.text,
        );
    } else if layer.fill_mode == FillMode::Gradient {
        fill_changed |= gradient_controls(ui, layer, content_width, palette);
    } else {
        let (changed, pattern, open_picker) =
            media_controls(ui, layer, &pattern_previews, content_width, palette);
        fill_changed |= changed;
        selected_pattern = pattern;
        open_media_picker = open_picker;
    }

    let color_changed = selected_color != original_color;
    let mode_changed = layer.fill_mode != original_mode;
    let layer_id = layer.id.clone();
    if color_changed {
        layer.color = selected_color.to_srgba_unmultiplied();
    }
    if sample {
        state.sample_color = true;
    }
    if color_changed || mode_changed || fill_changed {
        state.record_edit(ui, before);
        state.dirty = true;
    }
    if let Some(message) = status_message {
        state.status = Some(message);
    }
    if let Some(pattern) = selected_pattern {
        if let Some(preview) = state.image_previews.get(pattern).cloned() {
            state
                .image_previews
                .insert(fill_preview_key(&layer_id), preview);
        }
    }
    if open_media_picker {
        import_fill_media(ui, state);
    }
}

fn gradient_controls(
    ui: &mut egui::Ui,
    layer: &mut Layer,
    content_width: f32,
    palette: theme::Palette,
) -> bool {
    let mut changed = false;
    let types = [
        GradientType::Linear,
        GradientType::Radial,
        GradientType::Sweep,
    ];
    let type_gap = 6.0;
    let type_width = (content_width - type_gap * 2.0) / 3.0;
    let (types_rect, _) = ui.allocate_exact_size(Vec2::new(content_width, 34.0), Sense::hover());
    for (index, gradient_type) in types.into_iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(
                types_rect.left() + index as f32 * (type_width + type_gap),
                types_rect.top(),
            ),
            Vec2::new(type_width, 34.0),
        );
        let response = ui.interact(
            rect,
            ui.make_persistent_id(("gradient-type", index)),
            Sense::click(),
        );
        let active = layer.gradient_type == gradient_type;
        ui.painter().rect_filled(
            rect,
            7.0,
            if active {
                palette.nav_active_bg
            } else {
                palette.surface
            },
        );
        ui.painter().rect_stroke(
            rect,
            7.0,
            Stroke::new(
                1.0,
                if active {
                    palette.accent
                } else {
                    palette.border
                },
            ),
            egui::StrokeKind::Inside,
        );
        let icon = Rect::from_center_size(rect.center(), Vec2::new(20.0, 14.0));
        paint_gradient_type_icon(ui.painter(), icon, gradient_type, palette.text_muted);
        let clicked = response.clicked();
        response.on_hover_text(match gradient_type {
            GradientType::Linear => "Linear Gradient",
            GradientType::Radial => "Radial Gradient",
            GradientType::Sweep => "Sweep / Conic Gradient",
        });
        if clicked && !active {
            layer.gradient_type = gradient_type;
            changed = true;
        }
    }

    ui.add_space(2.0);
    let (bar_wrap, _) = ui.allocate_exact_size(Vec2::new(content_width, 38.0), Sense::hover());
    let bar_rect = Rect::from_min_max(
        Pos2::new(bar_wrap.left() + 4.0, bar_wrap.top() + 8.0),
        Pos2::new(bar_wrap.right() - 4.0, bar_wrap.top() + 30.0),
    );
    paint_gradient_stops(ui.painter(), bar_rect, &layer.gradient_stops);
    ui.painter().rect_stroke(
        bar_rect,
        5.0,
        Stroke::new(1.0, Color32::from_white_alpha(46)),
        egui::StrokeKind::Inside,
    );
    let bar_response = ui.interact(
        bar_rect,
        ui.make_persistent_id("gradient-stop-bar"),
        Sense::click(),
    );
    if bar_response.clicked() {
        if let Some(pointer) = bar_response.interact_pointer_pos() {
            let position =
                ((pointer.x - bar_rect.left()) / bar_rect.width() * 100.0).clamp(0.0, 100.0);
            let nearest = if (layer.gradient_stops[0].position - position).abs()
                <= (layer.gradient_stops[1].position - position).abs()
            {
                0
            } else {
                1
            };
            if layer.active_gradient_stop != nearest {
                layer.active_gradient_stop = nearest;
                changed = true;
            }
        }
    }
    for index in 0..2 {
        let stop = layer.gradient_stops[index];
        let center = Pos2::new(
            bar_rect.left() + bar_rect.width() * stop.position.clamp(0.0, 100.0) / 100.0,
            bar_rect.center().y,
        );
        let stop_rect = Rect::from_center_size(center, Vec2::new(16.0, bar_rect.height() + 8.0));
        let response = ui.interact(
            stop_rect,
            ui.make_persistent_id(("gradient-stop-handle", index)),
            Sense::click_and_drag(),
        );
        let selected = layer.active_gradient_stop.min(1) == index;
        ui.painter().rect_filled(
            stop_rect,
            4.0,
            Color32::from_rgba_unmultiplied(
                stop.color[0],
                stop.color[1],
                stop.color[2],
                stop.color[3],
            ),
        );
        ui.painter().rect_stroke(
            stop_rect,
            4.0,
            Stroke::new(
                2.0,
                if selected {
                    palette.accent
                } else {
                    palette.text_muted
                },
            ),
            egui::StrokeKind::Inside,
        );
        if response.clicked() && !selected {
            layer.active_gradient_stop = index;
            changed = true;
        }
        if response.dragged() {
            if let Some(pointer) = response.interact_pointer_pos() {
                layer.active_gradient_stop = index;
                layer.gradient_stops[index].position =
                    ((pointer.x - bar_rect.left()) / bar_rect.width() * 100.0).clamp(0.0, 100.0);
                changed = true;
            }
        }
        response.on_hover_text(format!(
            "Stop {}: {:.0}%",
            index + 1,
            stop.position.clamp(0.0, 100.0)
        ));
    }

    ui.add_space(2.0);
    let active_stop = layer.active_gradient_stop.min(1);
    let mut stop_color = color_from_bytes(layer.gradient_stops[active_stop].color);
    egui::Frame::NONE
        .fill(palette.card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(content_width - 20.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("Stop {} Color", active_stop + 1))
                        .size(11.0)
                        .color(palette.text_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "#{:02X}{:02X}{:02X}",
                            stop_color.r(),
                            stop_color.g(),
                            stop_color.b()
                        ))
                        .monospace()
                        .size(11.0)
                        .color(palette.text),
                    );
                    if ui.color_edit_button_srgba(&mut stop_color).changed() {
                        changed = true;
                    }
                });
            });
        });
    if changed {
        layer.gradient_stops[active_stop].color =
            [stop_color.r(), stop_color.g(), stop_color.b(), 255];
    }

    if layer.gradient_type != GradientType::Radial {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                egui::RichText::new("Angle")
                    .size(11.0)
                    .color(palette.text_muted),
            );
            let mut angle = layer.gradient_angle.clamp(0.0, 360.0);
            let slider_width = (content_width - 50.0 - 8.0 - 36.0).max(24.0);
            if ui
                .add_sized(
                    [slider_width, 18.0],
                    egui::Slider::new(&mut angle, 0.0..=360.0)
                        .step_by(1.0)
                        .show_value(false),
                )
                .changed()
            {
                layer.gradient_angle = angle;
                changed = true;
            }
            ui.label(
                egui::RichText::new(format!("{:.0}°", layer.gradient_angle))
                    .monospace()
                    .size(11.0)
                    .strong(),
            );
        });
    }
    changed
}

fn paint_gradient_type_icon(
    painter: &egui::Painter,
    rect: Rect,
    gradient_type: GradientType,
    color: Color32,
) {
    let palette = theme::palette();
    let border = Stroke::new(1.0, color);
    match gradient_type {
        GradientType::Linear => {
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(rect.left_top(), palette.input_bg);
            mesh.colored_vertex(rect.right_top(), palette.text);
            mesh.colored_vertex(rect.right_bottom(), palette.text);
            mesh.colored_vertex(rect.left_bottom(), palette.input_bg);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            painter.add(egui::Shape::mesh(mesh));
            painter.rect_stroke(rect, 2.0, border, egui::StrokeKind::Inside);
        }
        GradientType::Radial => {
            painter.rect_filled(rect, 2.0, palette.text);
            painter.circle_filled(rect.center(), rect.height() * 0.42, palette.input_bg);
            painter.rect_stroke(rect, 2.0, border, egui::StrokeKind::Inside);
        }
        GradientType::Sweep => {
            painter.rect_filled(rect, 2.0, palette.surface);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(rect.center().x, rect.center().y),
                    rect.right_top(),
                    rect.right_bottom(),
                ],
                palette.text,
                Stroke::NONE,
            ));
            painter.rect_stroke(rect, 2.0, border, egui::StrokeKind::Inside);
        }
    }
}

pub(crate) fn paint_gradient_stops(painter: &egui::Painter, rect: Rect, stops: &[GradientStop; 2]) {
    let mut sorted = *stops;
    sorted.sort_by(|left, right| left.position.total_cmp(&right.position));
    let left_position = sorted[0].position.clamp(0.0, 100.0) / 100.0;
    let right_position = sorted[1].position.clamp(0.0, 100.0) / 100.0;
    let first = color_from_bytes(sorted[0].color);
    let second = color_from_bytes(sorted[1].color);
    let start = rect.left() + rect.width() * left_position;
    let end = rect.left() + rect.width() * right_position;
    if left_position > 0.0 {
        painter.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(start, rect.bottom())),
            0.0,
            first,
        );
    }
    if end > start {
        let gradient_rect =
            Rect::from_min_max(Pos2::new(start, rect.top()), Pos2::new(end, rect.bottom()));
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(gradient_rect.left_top(), first);
        mesh.colored_vertex(gradient_rect.right_top(), second);
        mesh.colored_vertex(gradient_rect.right_bottom(), second);
        mesh.colored_vertex(gradient_rect.left_bottom(), first);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    } else {
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(start, rect.top()), rect.max),
            0.0,
            second,
        );
    }
    if right_position < 1.0 {
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(end, rect.top()), rect.max),
            0.0,
            second,
        );
    }
}

fn media_controls(
    ui: &mut egui::Ui,
    layer: &mut Layer,
    pattern_previews: &[Option<egui::TextureId>; 3],
    content_width: f32,
    palette: theme::Palette,
) -> (bool, Option<&'static str>, bool) {
    let mut changed = false;
    let mut selected_pattern = None;
    let (picker_rect, picker_response) =
        ui.allocate_exact_size(Vec2::new(content_width, 40.0), Sense::click());
    ui.painter().rect_filled(picker_rect, 8.0, palette.surface);
    ui.painter().rect_stroke(
        picker_rect,
        8.0,
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    let media_label = layer
        .fill_media_name
        .as_deref()
        .unwrap_or("Select image or pattern...");
    ui.painter().text(
        Pos2::new(picker_rect.left() + 10.0, picker_rect.center().y),
        Align2::LEFT_CENTER,
        media_label,
        egui::FontId::proportional(11.5),
        palette.text,
    );
    let media_icon = Rect::from_center_size(
        Pos2::new(picker_rect.right() - 20.0, picker_rect.center().y),
        Vec2::splat(17.0),
    );
    paint_media_icon(ui.painter(), media_icon, palette.text);
    let picker_clicked = picker_response.clicked();
    picker_response.on_hover_text("Select image");

    ui.add_space(2.0);
    let (fit_rect, _) = ui.allocate_exact_size(Vec2::new(content_width, 44.0), Sense::hover());
    ui.painter().rect_filled(fit_rect, 8.0, palette.input_bg);
    ui.painter().rect_stroke(
        fit_rect,
        8.0,
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    let fit_options = [
        (FillMediaFit::Cover, "Fill"),
        (FillMediaFit::Contain, "Fit"),
        (FillMediaFit::Stretch, "Stretch"),
    ];
    let fit_gap = 4.0;
    let fit_width = (content_width - 10.0 - fit_gap * 2.0) / 3.0;
    for (index, (fit, label)) in fit_options.into_iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(
                fit_rect.left() + 5.0 + index as f32 * (fit_width + fit_gap),
                fit_rect.top() + 5.0,
            ),
            Vec2::new(fit_width, 34.0),
        );
        let response = ui.interact(
            rect,
            ui.make_persistent_id(("fill-media-fit", index)),
            Sense::click(),
        );
        let active = layer.fill_media_fit == fit;
        if active {
            ui.painter().rect_filled(rect, 6.0, palette.nav_active_bg);
        } else if response.hovered() {
            ui.painter().rect_filled(
                rect,
                6.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 15),
            );
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.0),
            if active {
                palette.accent
            } else {
                palette.text_muted
            },
        );
        if response.clicked() && !active {
            layer.fill_media_fit = fit;
            changed = true;
        }
    }

    ui.add_space(2.0);
    ui.label(
        egui::RichText::new("Built-in Samples")
            .size(11.0)
            .color(palette.text_muted),
    );
    ui.add_space(4.0);
    let thumb_gap = 6.0;
    let thumb_width = (content_width - thumb_gap * 2.0) / 3.0;
    let (samples_rect, _) = ui.allocate_exact_size(Vec2::new(content_width, 42.0), Sense::hover());
    for (index, preview) in pattern_previews.iter().enumerate() {
        let Some(texture) = *preview else { continue };
        let source = BUILTIN_PATTERNS[index];
        let name = source.trim_start_matches("builtin:");
        let rect = Rect::from_min_size(
            Pos2::new(
                samples_rect.left() + index as f32 * (thumb_width + thumb_gap),
                samples_rect.top(),
            ),
            Vec2::new(thumb_width, 42.0),
        );
        let response = ui.interact(
            rect,
            ui.make_persistent_id(("fill-media-sample", index)),
            Sense::click(),
        );
        let active = layer.fill_media_source.as_deref() == Some(source);
        ui.painter().rect_filled(rect, 6.0, palette.card);
        ui.painter().image(
            texture,
            rect.shrink(1.0),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        ui.painter()
            .rect_filled(rect, 6.0, Color32::from_rgba_unmultiplied(0, 0, 0, 45));
        ui.painter().text(
            rect.center() + Vec2::new(0.0, 1.0),
            Align2::CENTER_CENTER,
            name,
            egui::FontId::proportional(9.0),
            Color32::from_black_alpha(220),
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            name,
            egui::FontId::proportional(9.0),
            Color32::WHITE,
        );
        ui.painter().rect_stroke(
            rect,
            6.0,
            Stroke::new(
                if active { 1.5 } else { 1.0 },
                if active {
                    palette.accent
                } else {
                    palette.border
                },
            ),
            egui::StrokeKind::Inside,
        );
        let clicked = response.clicked();
        response.on_hover_text(name);
        if clicked {
            layer.fill_mode = FillMode::Media;
            layer.fill_media_name = Some(name.to_owned());
            layer.fill_media_source = Some(source.into());
            selected_pattern = Some(source);
            changed = true;
        }
    }
    (changed, selected_pattern, picker_clicked)
}

fn paint_media_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let point = |x: f32, y: f32| {
        Pos2::new(
            rect.left() + rect.width() * x / 24.0,
            rect.top() + rect.height() * y / 24.0,
        )
    };
    painter.rect_stroke(
        Rect::from_min_max(point(3.0, 5.0), point(21.0, 19.0)),
        rect.width() * 2.0 / 24.0,
        Stroke::new(rect.width() * 1.8 / 24.0, color),
        egui::StrokeKind::Inside,
    );
    let star = [
        (12.0, 8.5),
        (13.0, 10.8),
        (15.5, 11.0),
        (13.6, 12.6),
        (14.2, 15.0),
        (12.0, 13.7),
        (9.8, 15.0),
        (10.4, 12.6),
        (8.5, 11.0),
        (11.0, 10.8),
    ]
    .map(|(x, y)| point(x, y));
    painter.add(egui::Shape::convex_polygon(
        star.to_vec(),
        color,
        Stroke::NONE,
    ));
}

const BUILTIN_PATTERNS: [&str; 3] = [
    "builtin:Cyber Grid",
    "builtin:Sunset Wave",
    "builtin:Forest Mist",
];

fn ensure_pattern_previews(ctx: &egui::Context, state: &mut EditorState) {
    for key in BUILTIN_PATTERNS {
        if state.image_previews.contains_key(key) {
            continue;
        }
        let Some(image) = builtin_pattern_image(key.trim_start_matches("builtin:")) else {
            continue;
        };
        let preview = image_to_texture(ctx, key.to_owned(), image, 2048);
        state.image_previews.insert(key.to_owned(), preview);
    }
}

pub(crate) fn load_fills(ctx: &egui::Context, state: &mut EditorState, limit: u32) {
    ensure_pattern_previews(ctx, state);
    let mut layers = Vec::new();
    crate::state::collect_layers(&state.layers, &mut layers);
    let sources = layers
        .into_iter()
        .filter(|layer| {
            !state
                .image_previews
                .contains_key(&fill_preview_key(&layer.id))
        })
        .filter_map(|layer| {
            layer.fill_media_source.as_ref().map(|source| {
                (
                    layer.id.clone(),
                    source.clone(),
                    layer.fill_media_name.clone(),
                )
            })
        })
        .collect::<Vec<_>>();
    for (layer_id, source, name) in sources {
        match decode_fill_source(&source) {
            Ok(image) => {
                let key = fill_preview_key(&layer_id);
                let preview = image_to_texture(ctx, key.clone(), image, limit);
                state.image_previews.insert(key, preview);
            }
            Err(error) => {
                state.status = Some(format!(
                    "Could not load fill image {}: {error}",
                    name.as_deref().unwrap_or(&layer_id)
                ));
            }
        }
    }
}

pub(crate) fn decode_fill_source(source: &str) -> Result<DynamicImage, String> {
    if let Some(name) = source.strip_prefix("builtin:") {
        return builtin_pattern_image(name)
            .ok_or_else(|| format!("unknown built-in pattern {name}"));
    }
    if let Some(data_url) = source.strip_prefix("data:image/") {
        let (_, payload) = data_url
            .split_once(',')
            .ok_or_else(|| "malformed image data URL".to_owned())?;
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(payload)
            .map_err(|error| format!("could not decode image data: {error}"))?;
        return image::load_from_memory(&bytes)
            .map_err(|error| format!("could not decode image: {error}"));
    }
    image::open(source).map_err(|error| error.to_string())
}

fn image_to_texture(
    ctx: &egui::Context,
    name: String,
    image: DynamicImage,
    limit: u32,
) -> (egui::TextureHandle, [u32; 2]) {
    let dimensions = [image.width(), image.height()];
    let rgba = if dimensions[0].max(dimensions[1]) > limit {
        image.thumbnail(limit, limit).into_rgba8()
    } else {
        image.into_rgba8()
    };
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    );
    (
        ctx.load_texture(name, color_image, egui::TextureOptions::LINEAR),
        dimensions,
    )
}

fn builtin_pattern_image(name: &str) -> Option<DynamicImage> {
    const WIDTH: u32 = 320;
    const HEIGHT: u32 = 200;
    let mut image = RgbaImage::new(WIDTH, HEIGHT);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let pixel = match name {
                "Cyber Grid" => {
                    let t = ((x as f32 * WIDTH as f32 + y as f32 * HEIGHT as f32)
                        / (WIDTH.pow(2) + HEIGHT.pow(2)) as f32)
                        .clamp(0.0, 1.0);
                    let mut rgb = interpolate_rgb([15, 23, 42], [30, 58, 138], t);
                    if x % 40 == 0 || y % 40 == 0 {
                        rgb = overlay_rgb(rgb, [56, 189, 248], 0.35);
                    }
                    Rgba([rgb[0], rgb[1], rgb[2], 255])
                }
                "Sunset Wave" => {
                    let t = y as f32 / (HEIGHT - 1) as f32;
                    let mut rgb = if t < 0.55 {
                        interpolate_rgb([249, 115, 22], [236, 72, 153], t / 0.55)
                    } else {
                        interpolate_rgb([236, 72, 153], [49, 46, 129], (t - 0.55) / 0.45)
                    };
                    let sun_distance = (x as f32 - 160.0).powi(2) + (y as f32 - 96.0).powi(2);
                    if sun_distance <= 46.0_f32.powi(2) {
                        rgb = overlay_rgb(rgb, [254, 240, 138], 0.85);
                    }
                    let wave_t = if x <= 160 {
                        x as f32 / 160.0
                    } else {
                        (x as f32 - 160.0) / 160.0
                    };
                    let wave_y = if x <= 160 {
                        130.0 - 40.0 * wave_t * (1.0 - wave_t)
                    } else {
                        130.0 + 40.0 * wave_t * (1.0 - wave_t)
                    };
                    if y as f32 >= wave_y {
                        rgb = overlay_rgb(rgb, [30, 27, 75], 0.65);
                    }
                    Rgba([rgb[0], rgb[1], rgb[2], 255])
                }
                "Forest Mist" => {
                    let t = ((x as f32 * WIDTH as f32 + y as f32 * HEIGHT as f32)
                        / (WIDTH.pow(2) + HEIGHT.pow(2)) as f32)
                        .clamp(0.0, 1.0);
                    let mut rgb = if t < 0.5 {
                        interpolate_rgb([6, 78, 59], [15, 118, 110], t * 2.0)
                    } else {
                        interpolate_rgb([15, 118, 110], [2, 44, 34], (t - 0.5) * 2.0)
                    };
                    let (bar, alpha) = if (36..56).contains(&x) {
                        (true, 0.6)
                    } else if (140..168).contains(&x) {
                        (true, 0.5)
                    } else if (250..268).contains(&x) {
                        (true, 0.65)
                    } else {
                        (false, 0.0)
                    };
                    if bar {
                        rgb = overlay_rgb(rgb, [2, 44, 34], alpha);
                    }
                    Rgba([rgb[0], rgb[1], rgb[2], 255])
                }
                _ => return None,
            };
            image.put_pixel(x, y, pixel);
        }
    }
    Some(DynamicImage::ImageRgba8(image))
}

fn interpolate_rgb(start: [u8; 3], end: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|index| {
        (f32::from(start[index]) + (f32::from(end[index]) - f32::from(start[index])) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    })
}

fn overlay_rgb(base: [u8; 3], overlay: [u8; 3], alpha: f32) -> [u8; 3] {
    std::array::from_fn(|index| {
        (f32::from(base[index]) * (1.0 - alpha) + f32::from(overlay[index]) * alpha).round() as u8
    })
}

fn import_fill_media(ui: &egui::Ui, state: &mut EditorState) {
    #[cfg(target_os = "android")]
    if let Some(id) = state.selected_layer.clone() {
        crate::android::request(ui.ctx(), crate::android::Import::Fill(id));
    }
    #[cfg(not(target_os = "android"))]
    if let Some(path) = rfd::FileDialog::new()
        .add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp"])
        .pick_file()
    {
        import_fill_path(ui.ctx(), state, &path);
    }
}

pub(crate) fn import_fill_path(
    ctx: &egui::Context,
    state: &mut EditorState,
    path: &std::path::Path,
) {
    let name = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("Image")
        .to_owned();
    let mime = image_mime_type(path);
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            state.status = Some(format!("Could not read image {}: {error}", path.display()));
            return;
        }
    };
    apply_fill_media_bytes(ctx, state, name, mime, bytes);
}

fn apply_fill_media_bytes(
    ctx: &egui::Context,
    state: &mut EditorState,
    name: String,
    mime: String,
    bytes: Vec<u8>,
) {
    if bytes.len() > 20 * 1024 * 1024 {
        state.status = Some("Image exceeds the 20 MiB shared-project limit".to_owned());
        return;
    }
    let image = match image::load_from_memory(&bytes) {
        Ok(image) => image,
        Err(error) => {
            state.status = Some(format!("Could not decode image: {error}"));
            return;
        }
    };
    let Some(layer_id) = state.selected_layer.clone() else {
        state.status = Some("Select a layer before applying an image fill".to_owned());
        return;
    };
    use base64::Engine;
    let source = format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    );
    state.record_history();
    let texture = image_to_texture(ctx, format!("fill-media:{layer_id}"), image, 2048);
    if let Some(layer) = state.selected_mut() {
        layer.fill_mode = FillMode::Media;
        layer.fill_media_name = Some(name.clone());
        layer.fill_media_source = Some(source.into());
    }
    state
        .image_previews
        .insert(fill_preview_key(&layer_id), texture);
    state.dirty = true;
    state.status = Some(format!("Applied {name} as fill"));
}

fn image_mime_type(path: &std::path::Path) -> String {
    match path
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => "image/png",
    }
    .to_owned()
}

fn paint_color_fill_tool(painter: &egui::Painter, rect: Rect, index: usize, color: Color32) {
    let point = |x: f32, y: f32| {
        Pos2::new(
            rect.left() + rect.width() * x / 24.0,
            rect.top() + rect.height() * y / 24.0,
        )
    };
    let stroke = Stroke::new(1.8 * rect.width() / 24.0, color);
    match index {
        0 => {
            let outline = [
                (19.0, 5.0),
                (10.0, 14.0),
                (6.0, 15.0),
                (7.0, 11.0),
                (16.0, 2.0),
                (16.5, 1.5),
                (17.3, 1.1),
                (18.2, 1.3),
                (19.2, 2.0),
                (19.8, 3.0),
                (19.7, 4.0),
            ]
            .map(|(x, y)| point(x, y));
            painter.add(egui::Shape::closed_line(outline.to_vec(), stroke));
            painter.line_segment([point(14.0, 4.0), point(20.0, 10.0)], stroke);
        }
        1 => {
            painter.rect_stroke(
                Rect::from_min_max(point(4.0, 6.0), point(20.0, 18.0)),
                2.0 * rect.width() / 24.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.circle_filled(point(9.0, 12.0), 1.5 * rect.width() / 24.0, color);
        }
        _ => {
            let mut outline = Vec::with_capacity(30);
            for step in 0..=12 {
                let angle = (-90.0 - 180.0 * step as f32 / 12.0).to_radians();
                outline.push(point(12.0 + 9.0 * angle.cos(), 12.0 + 9.0 * angle.sin()));
            }
            outline.extend(
                [
                    (12.9, 21.0),
                    (13.7, 20.5),
                    (14.0, 19.0),
                    (13.9, 18.5),
                    (13.65, 18.1),
                    (13.5, 17.7),
                    (13.8, 17.2),
                    (14.0, 16.5),
                    (14.5, 15.2),
                    (16.0, 14.5),
                    (18.4, 14.5),
                    (19.4, 14.2),
                    (20.6, 13.0),
                    (21.0, 11.3),
                    (20.7, 9.2),
                    (20.0, 7.0),
                    (18.7, 5.2),
                    (16.2, 3.8),
                    (14.0, 3.2),
                    (12.0, 3.0),
                ]
                .into_iter()
                .map(|(x, y)| point(x, y)),
            );
            painter.add(egui::Shape::closed_line(outline, stroke));
            for (x, y) in [(8.0, 11.0), (11.0, 7.5), (15.0, 8.5)] {
                painter.circle_filled(point(x, y), rect.width() / 24.0, color);
            }
        }
    }
}

fn blending(ui: &mut egui::Ui, state: &mut EditorState) {
    if state.selected().is_none() {
        ui.label("Select a layer in the timeline first.");
        return;
    }
    let before = state.edit_snapshot(ui);
    let playhead_sec = state.playhead_sec;
    let mut open_group = state.blending_open_group.clone();
    let mut curve_open = state.blending_curve_open;
    let mut changed = false;
    let mut go_back = false;
    let mut status_message = None;
    let Some(layer) = state.selected_mut() else {
        return;
    };
    if open_group.is_none() {
        open_group = Some(if layer.blend_mode == BlendMode::Normal {
            String::new()
        } else {
            layer.blend_mode.group().to_owned()
        });
    }

    let has_keyframes = !layer.opacity_keyframes.is_empty();
    let opened_group = open_group.as_deref().unwrap_or_default();
    let shell_height = blending_shell_height(opened_group, has_keyframes, curve_open);
    let shell_width = ui.available_width();
    let shell_size = Vec2::new(shell_width, shell_height);
    ui.allocate_ui_with_layout(
        shell_size,
        egui::Layout::left_to_right(Align::Min),
        |shell| {
            shell.spacing_mut().item_spacing.x = 0.0;
            let rail_rect = shell
                .allocate_exact_size(Vec2::new(38.0, shell_height), Sense::hover())
                .0;
            paint_bs_rail_background(shell.painter(), rail_rect);
            for (index, (icon, tooltip)) in [
                (BorderRailIcon::Back, "Back to Layer Actions"),
                (BorderRailIcon::Keyframe, "Add / Remove Opacity Keyframe"),
                (BorderRailIcon::Curve, "Opacity Curve / Easing"),
            ]
            .into_iter()
            .enumerate()
            {
                let button_rect = Rect::from_min_size(
                    Pos2::new(
                        rail_rect.left() + 5.0,
                        rail_rect.top() + 8.0 + index as f32 * 38.0,
                    ),
                    Vec2::splat(28.0),
                );
                let is_keyframe = layer
                    .opacity_keyframes
                    .iter()
                    .any(|frame| (frame.time_sec - playhead_sec).abs() < 0.015);
                let response = paint_bs_rail_button(
                    shell,
                    button_rect,
                    icon,
                    match icon {
                        BorderRailIcon::Back => false,
                        BorderRailIcon::Keyframe => is_keyframe,
                        BorderRailIcon::Curve => curve_open,
                        BorderRailIcon::More => false,
                    },
                );
                if response.on_hover_text(tooltip).clicked() {
                    match icon {
                        BorderRailIcon::Back => go_back = true,
                        BorderRailIcon::Keyframe => {
                            if let Some(index) = layer
                                .opacity_keyframes
                                .iter()
                                .position(|frame| (frame.time_sec - playhead_sec).abs() < 0.015)
                            {
                                layer.opacity_keyframes.remove(index);
                                status_message = Some("Removed opacity keyframe".to_owned());
                            } else {
                                layer.opacity_keyframes.push(OpacityKeyframe {
                                    curve: None,
                                    time_sec: (playhead_sec * 1000.0).round() / 1000.0,
                                    opacity: layer.opacity.clamp(0.0, 1.0),
                                });
                                layer.opacity_keyframes.sort_by(|left, right| {
                                    left.time_sec.total_cmp(&right.time_sec)
                                });
                                status_message = Some(format!(
                                    "Opacity keyframe added: {:.0}%",
                                    layer.opacity * 100.0
                                ));
                            }
                            changed = true;
                        }
                        BorderRailIcon::Curve => curve_open = !curve_open,
                        BorderRailIcon::More => {}
                    }
                }
            }

            shell.add_space(10.0);
            let main_width = (shell_width - 48.0).max(0.0);
            shell.allocate_ui_with_layout(
                Vec2::new(main_width, shell_height),
                egui::Layout::top_down(Align::Min),
                |main| {
                    main.spacing_mut().item_spacing.y = 0.0;
                    main.set_width(main_width);
                    main.add_space(0.0);
                    draw_blending_opacity_row(main, layer, &mut changed);
                    main.add_space(6.0);
                    main.add_space(8.0);
                    if !layer.opacity_keyframes.is_empty() {
                        draw_opacity_keyframe_strip(main, layer, &mut changed, &mut status_message);
                        main.add_space(8.0);
                    }
                    if curve_open {
                        draw_opacity_curve_panel(main, layer, &mut changed, &mut status_message);
                        main.add_space(8.0);
                    }
                    draw_blend_categories(main, layer, &mut open_group, &mut changed);
                },
            );
        },
    );
    state.blending_open_group = open_group;
    state.blending_curve_open = curve_open;
    if go_back {
        state.tab = InspectorTab::LayerActions;
    }
    if let Some(message) = status_message {
        state.status = Some(message);
    }
    if changed {
        state.record_edit(ui, before);
        state.dirty = true;
    }
}

#[derive(Clone, Copy)]
struct BlendCategory {
    name: &'static str,
    modes: &'static [BlendMode],
    single: bool,
}

const BLEND_CATEGORIES: &[BlendCategory] = &[
    BlendCategory {
        name: "Normal",
        modes: &[BlendMode::Normal],
        single: true,
    },
    BlendCategory {
        name: "Darken",
        modes: &[
            BlendMode::Multiply,
            BlendMode::Darken,
            BlendMode::DarkerColor,
            BlendMode::ColorBurn,
            BlendMode::LinearBurn,
        ],
        single: false,
    },
    BlendCategory {
        name: "Lighten",
        modes: &[
            BlendMode::Screen,
            BlendMode::Lighten,
            BlendMode::LighterColor,
            BlendMode::ColorDodge,
            BlendMode::LinearDodge,
        ],
        single: false,
    },
    BlendCategory {
        name: "Contrast",
        modes: &[
            BlendMode::Overlay,
            BlendMode::SoftLight,
            BlendMode::HardLight,
            BlendMode::SoftOverlay,
            BlendMode::VividLight,
            BlendMode::LinearLight,
            BlendMode::PinLight,
        ],
        single: false,
    },
    BlendCategory {
        name: "Difference",
        modes: &[
            BlendMode::Difference,
            BlendMode::Exclusion,
            BlendMode::Subtract,
            BlendMode::Divide,
        ],
        single: false,
    },
    BlendCategory {
        name: "Color",
        modes: &[
            BlendMode::Hue,
            BlendMode::Saturation,
            BlendMode::Color,
            BlendMode::Luminance,
        ],
        single: false,
    },
    BlendCategory {
        name: "Mask",
        modes: &[BlendMode::Mask, BlendMode::Exclude],
        single: false,
    },
];

fn blending_shell_height(open_group: &str, has_keyframes: bool, curve_open: bool) -> f32 {
    let list_height = BLEND_CATEGORIES.len() as f32 * 36.0
        + BLEND_CATEGORIES.len().saturating_sub(1) as f32 * 6.0
        + if open_group.is_empty() { 0.0 } else { 82.0 };
    let mut height = 36.0 + 8.0 + list_height;
    if has_keyframes {
        height += 8.0 + 34.0;
    }
    if curve_open {
        height += 8.0 + 118.0;
    }
    height.max(290.0)
}

fn draw_blending_opacity_row(ui: &mut egui::Ui, layer: &mut Layer, changed: &mut bool) {
    let palette = theme::palette();
    let gap = ui.spacing().item_spacing.x;
    let slider_width = (ui.available_width() - 20.0 - 48.0 - 2.0 * gap).max(28.0);
    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        paint_blending_opacity_icon(ui.painter(), icon_rect);
        let (slider_rect, response) =
            ui.allocate_exact_size(Vec2::new(slider_width, 20.0), Sense::click_and_drag());
        let painter = ui.painter();
        let track_rect = blending_opacity_track_rect(slider_rect);
        let value = layer.opacity.clamp(0.0, 1.0);
        let knob_x = egui::lerp(track_rect.x_range(), value);
        painter.rect_filled(track_rect, 2.0, palette.border);
        painter.rect_filled(
            Rect::from_min_max(track_rect.min, Pos2::new(knob_x, track_rect.bottom())),
            2.0,
            palette.accent,
        );
        painter.circle_filled(
            Pos2::new(knob_x, track_rect.center().y),
            8.0,
            palette.accent_soft,
        );
        painter.circle_filled(
            Pos2::new(knob_x, track_rect.center().y),
            6.0,
            palette.accent,
        );
        painter.circle_stroke(
            Pos2::new(knob_x, track_rect.center().y),
            6.0,
            Stroke::new(1.5, palette.panel),
        );
        if response.clicked() || response.dragged() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let next =
                    ((pointer.x - track_rect.left()) / track_rect.width().max(1.0)).clamp(0.0, 1.0);
                if (next - layer.opacity).abs() > f32::EPSILON {
                    layer.opacity = next;
                    *changed = true;
                }
            }
        }
        response.on_hover_text(format!("Opacity: {:.0}%", layer.opacity * 100.0));

        let (value_rect, _) = ui.allocate_exact_size(Vec2::new(48.0, 26.0), Sense::hover());
        let value_rect =
            Rect::from_min_size(value_rect.min - Vec2::new(0.0, 3.0), value_rect.size());
        let painter = ui.painter();
        painter.rect_filled(value_rect, 6.0, palette.input_bg);
        painter.rect_stroke(
            value_rect,
            6.0,
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        painter.text(
            value_rect.center(),
            Align2::CENTER_CENTER,
            format!("{:.0}%", layer.opacity * 100.0),
            egui::FontId::monospace(11.0),
            palette.text,
        );
    });
}

fn blending_opacity_track_rect(slider_rect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(slider_rect.left(), slider_rect.center().y - 2.0),
        Pos2::new(
            (slider_rect.right() - 8.0).max(slider_rect.left() + 1.0),
            slider_rect.center().y + 2.0,
        ),
    )
}

fn paint_blending_opacity_icon(painter: &egui::Painter, rect: Rect) {
    let muted = theme::palette().text_muted;
    let center = rect.center();
    painter.circle_filled(center - Vec2::new(3.0, 0.0), 5.5, muted.gamma_multiply(0.7));
    let dotted_center = center + Vec2::new(3.0, 0.0);
    for index in 0..10 {
        let angle = std::f32::consts::TAU * index as f32 / 10.0;
        let start = dotted_center + Vec2::new(angle.cos(), angle.sin()) * 4.1;
        let end = dotted_center + Vec2::new(angle.cos(), angle.sin()) * 5.8;
        painter.line_segment([start, end], Stroke::new(1.4, muted));
    }
}

fn draw_opacity_keyframe_strip(
    ui: &mut egui::Ui,
    layer: &mut Layer,
    changed: &mut bool,
    status_message: &mut Option<String>,
) {
    let palette = theme::palette();
    egui::Frame::new()
        .fill(palette.card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(7.0)
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let count = layer.opacity_keyframes.len();
                ui.label(
                    egui::RichText::new(format!(
                        "{count} opacity keyframe{}",
                        if count == 1 { "" } else { "s" }
                    ))
                    .size(10.5)
                    .color(palette.text_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Clear").clicked() {
                        layer.opacity_keyframes.clear();
                        *changed = true;
                        *status_message = Some("Cleared opacity keyframes".to_owned());
                    }
                });
            });
        });
}

fn draw_opacity_curve_panel(
    ui: &mut egui::Ui,
    layer: &mut Layer,
    changed: &mut bool,
    status_message: &mut Option<String>,
) {
    let palette = theme::palette();
    egui::Frame::new()
        .fill(palette.card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(8, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Opacity Curve / Easing")
                        .size(10.5)
                        .strong()
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(border_shadow_easing_label(layer.opacity_easing))
                            .size(9.5)
                            .color(palette.accent),
                    );
                });
            });
            ui.add_space(6.0);
            let (graph_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(graph_rect, 5.0, palette.canvas);
            painter.rect_stroke(
                graph_rect,
                5.0,
                Stroke::new(1.0, palette.border),
                egui::StrokeKind::Inside,
            );
            for step in 1..4 {
                let x = egui::lerp(graph_rect.x_range(), step as f32 / 4.0);
                let y = egui::lerp(graph_rect.y_range(), step as f32 / 4.0);
                painter.line_segment(
                    [
                        Pos2::new(x, graph_rect.top()),
                        Pos2::new(x, graph_rect.bottom()),
                    ],
                    Stroke::new(1.0, palette.border),
                );
                painter.line_segment(
                    [
                        Pos2::new(graph_rect.left(), y),
                        Pos2::new(graph_rect.right(), y),
                    ],
                    Stroke::new(1.0, palette.border),
                );
            }
            let points = (0..=32)
                .map(|index| {
                    let t = index as f32 / 32.0;
                    Pos2::new(
                        egui::lerp(graph_rect.x_range(), t),
                        egui::lerp(
                            graph_rect.y_range(),
                            1.0 - easing_value(layer.opacity_easing, t),
                        ),
                    )
                })
                .collect::<Vec<_>>();
            painter.add(egui::Shape::line(points, Stroke::new(2.0, palette.accent)));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let spacing = 4.0;
                ui.spacing_mut().item_spacing.x = spacing;
                let available_width = ui.available_width();
                let compact_labels = available_width < 180.0;
                let width = ((available_width - spacing * 3.0) / 4.0).max(28.0);
                for (easing, label, compact_label) in [
                    (BorderShadowEasing::Linear, "Linear", "Linear"),
                    (BorderShadowEasing::EaseIn, "Ease In", "In"),
                    (BorderShadowEasing::EaseOut, "Ease Out", "Out"),
                    (BorderShadowEasing::EaseInOut, "Ease In-Out", "In-Out"),
                ] {
                    let active = layer.opacity_easing == easing;
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
                    ui.painter().rect_filled(
                        rect,
                        5.0,
                        if active {
                            palette.accent_soft
                        } else {
                            palette.surface
                        },
                    );
                    ui.painter().rect_stroke(
                        rect,
                        5.0,
                        Stroke::new(
                            1.0,
                            if active {
                                palette.accent
                            } else {
                                palette.border
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        if compact_labels { compact_label } else { label },
                        egui::FontId::proportional(9.0),
                        if active {
                            palette.accent
                        } else {
                            palette.text_muted
                        },
                    );
                    if response.clicked() && !active {
                        layer.opacity_easing = easing;
                        *changed = true;
                        *status_message = Some(format!(
                            "Opacity easing: {}",
                            border_shadow_easing_label(easing)
                        ));
                    }
                    response.on_hover_text(label);
                }
            });
        });
}

fn draw_blend_categories(
    ui: &mut egui::Ui,
    layer: &mut Layer,
    open_group: &mut Option<String>,
    changed: &mut bool,
) {
    let palette = theme::palette();
    for (index, category) in BLEND_CATEGORIES.iter().enumerate() {
        let has_active = category.modes.contains(&layer.blend_mode);
        let is_open = !category.single && open_group.as_deref() == Some(category.name);
        let active_label = if has_active {
            layer.blend_mode.label()
        } else {
            ""
        };
        let group_stroke = if has_active {
            palette.accent_dark
        } else {
            palette.border
        };
        egui::Frame::new()
            .fill(palette.card)
            .stroke(Stroke::new(1.0, group_stroke))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |group| {
                let width = group.available_width();
                let (header_rect, response) =
                    group.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
                group.painter().rect_filled(
                    header_rect,
                    8.0,
                    if response.hovered() {
                        palette.surface_hover
                    } else {
                        Color32::TRANSPARENT
                    },
                );
                let label_x = header_rect.left() + if category.single { 10.0 } else { 27.0 };
                group.painter().text(
                    Pos2::new(label_x, header_rect.center().y),
                    Align2::LEFT_CENTER,
                    category.name,
                    egui::FontId::proportional(12.0),
                    palette.text,
                );
                if !category.single {
                    let caret_center = Pos2::new(header_rect.left() + 14.0, header_rect.center().y);
                    let rotation = if is_open {
                        std::f32::consts::FRAC_PI_2
                    } else {
                        0.0
                    };
                    let (sin, cos) = rotation.sin_cos();
                    let points = [
                        Vec2::new(-2.5, -4.0),
                        Vec2::new(2.5, 0.0),
                        Vec2::new(-2.5, 4.0),
                    ]
                    .map(|point| {
                        caret_center
                            + Vec2::new(
                                point.x * cos - point.y * sin,
                                point.x * sin + point.y * cos,
                            )
                    });
                    group.painter().add(egui::Shape::convex_polygon(
                        points.to_vec(),
                        if is_open {
                            Color32::from_rgb(220, 227, 242)
                        } else {
                            Color32::from_rgb(140, 150, 173)
                        },
                        Stroke::NONE,
                    ));
                }
                if has_active {
                    paint_blend_active_pill(
                        group.painter(),
                        header_rect,
                        category.name,
                        active_label,
                    );
                }
                if response.clicked() {
                    if category.single {
                        if layer.blend_mode != BlendMode::Normal {
                            layer.blend_mode = BlendMode::Normal;
                            *changed = true;
                        }
                    } else if is_open {
                        *open_group = Some(String::new());
                    } else {
                        *open_group = Some(category.name.to_owned());
                    }
                }

                if is_open {
                    group.add_space(2.0);
                    egui::Frame::NONE
                        .inner_margin(egui::Margin {
                            left: 8,
                            right: 8,
                            top: 0,
                            bottom: 10,
                        })
                        .show(group, |body| {
                            egui::ScrollArea::horizontal()
                                .id_salt(("blend-cards", category.name))
                                .auto_shrink([false, true])
                                .max_height(72.0)
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                                )
                                .show(body, |cards| {
                                    cards.horizontal(|cards| {
                                        cards.spacing_mut().item_spacing.x = 8.0;
                                        for mode in category.modes {
                                            draw_blend_card(cards, *mode, layer, changed);
                                        }
                                    });
                                });
                        });
                }
            });
        if index + 1 < BLEND_CATEGORIES.len() {
            ui.add_space(6.0);
        }
    }
}

fn paint_blend_active_pill(
    painter: &egui::Painter,
    header_rect: Rect,
    category_name: &str,
    label: &str,
) {
    let palette = theme::palette();
    let text_width = label.chars().count() as f32 * 5.9;
    let pill_width = text_width + 28.0;
    let pill_rect = Rect::from_center_size(
        Pos2::new(
            header_rect.right() - pill_width * 0.5 - 8.0,
            header_rect.center().y,
        ),
        Vec2::new(pill_width, 22.0),
    );
    painter.text(
        Pos2::new(pill_rect.left(), pill_rect.center().y),
        Align2::LEFT_CENTER,
        if category_name == "Normal" {
            "Normal"
        } else {
            label
        },
        egui::FontId::proportional(11.0),
        palette.accent,
    );
    let check_center = Pos2::new(pill_rect.right() - 9.0, pill_rect.center().y);
    painter.circle_filled(check_center, 8.5, palette.accent_dark);
    painter.line_segment(
        [
            check_center + Vec2::new(-3.0, 0.0),
            check_center + Vec2::new(-0.5, 2.5),
        ],
        Stroke::new(1.8, palette.accent_text),
    );
    painter.line_segment(
        [
            check_center + Vec2::new(-0.5, 2.5),
            check_center + Vec2::new(4.0, -3.0),
        ],
        Stroke::new(1.8, palette.accent_text),
    );
}

fn draw_blend_card(ui: &mut egui::Ui, mode: BlendMode, layer: &mut Layer, changed: &mut bool) {
    let palette = theme::palette();
    let (card_rect, response) = ui.allocate_exact_size(Vec2::new(58.0, 66.0), Sense::click());
    let thumb_rect = Rect::from_min_size(
        Pos2::new(card_rect.left() + 2.0, card_rect.top()),
        Vec2::new(54.0, 46.0),
    );
    let active = layer.blend_mode == mode;
    paint_blend_preview(
        ui.painter(),
        thumb_rect,
        mode,
        active,
        response.hovered(),
        layer.color32(),
    );
    ui.painter().text(
        Pos2::new(card_rect.center().x, card_rect.top() + 53.0),
        Align2::CENTER_TOP,
        mode.label(),
        egui::FontId::proportional(9.5),
        if active {
            palette.accent
        } else {
            palette.text_muted
        },
    );
    if response.hovered() {
        ui.painter()
            .rect_filled(thumb_rect.shrink(2.0), 8.0, palette.surface_hover);
    }
    if response.clicked() && layer.blend_mode != mode {
        layer.blend_mode = mode;
        *changed = true;
    }
    response.on_hover_text(format!("Blend Mode: {}", mode.label()));
}

fn paint_blend_preview(
    painter: &egui::Painter,
    rect: Rect,
    mode: BlendMode,
    active: bool,
    hovered: bool,
    source: Color32,
) {
    let palette = theme::palette();
    let border = if active {
        palette.accent
    } else if hovered {
        palette.border
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, 9.0, palette.canvas);
    let scene = painter.with_clip_rect(rect.shrink(2.0));
    let inner = rect.shrink(2.0);
    let horizon = inner.top() + inner.height() * 0.52;
    scene.rect_filled(
        Rect::from_min_max(inner.min, Pos2::new(inner.right(), horizon)),
        7.0,
        Color32::from_rgb(152, 199, 245),
    );
    scene.rect_filled(
        Rect::from_min_max(
            Pos2::new(inner.left(), horizon),
            Pos2::new(inner.right(), inner.bottom()),
        ),
        0.0,
        Color32::from_rgb(61, 68, 94),
    );
    let dy = inner.height() / 38.;
    let radius = (inner.height().min(inner.width()) * 0.4).min(15.);
    let left_peak = [
        Pos2::new(inner.left() + 4.0, inner.bottom()),
        Pos2::new(inner.left() + 4.0, inner.top() + 28.0 * dy),
        Pos2::new(inner.left() + 10.0, inner.top() + 22.0 * dy),
        Pos2::new(inner.left() + 16.0, inner.top() + 28.0 * dy),
        Pos2::new(inner.left() + 16.0, inner.bottom()),
    ];
    let right_peak = [
        Pos2::new(inner.right() - 17.0, inner.bottom()),
        Pos2::new(inner.right() - 17.0, inner.top() + 26.0 * dy),
        Pos2::new(inner.right() - 11.0, inner.top() + 20.0 * dy),
        Pos2::new(inner.right() - 5.0, inner.top() + 26.0 * dy),
        Pos2::new(inner.right() - 5.0, inner.bottom()),
    ];
    scene.add(egui::Shape::convex_polygon(
        left_peak.to_vec(),
        Color32::from_rgb(45, 51, 72),
        Stroke::NONE,
    ));
    scene.add(egui::Shape::convex_polygon(
        right_peak.to_vec(),
        Color32::from_rgb(36, 42, 61),
        Stroke::NONE,
    ));
    if mode == BlendMode::Mask {
        scene.circle_filled(
            inner.center(),
            radius,
            Color32::from_rgba_unmultiplied(255, 255, 255, 230),
        );
    } else if mode == BlendMode::Exclude {
        scene.circle_filled(inner.center(), radius, Color32::from_rgb(156, 163, 175));
        for (x, y) in [(-7.0, -7.0), (1.0, -7.0), (-7.0, 1.0), (1.0, 1.0)] {
            scene.rect_filled(
                Rect::from_center_size(inner.center() + Vec2::new(x, y), Vec2::splat(7.0)),
                0.0,
                Color32::from_rgb(209, 213, 219),
            );
        }
    } else {
        for (top, bottom, bg) in [
            (inner.top(), horizon, Color32::from_rgb(152, 199, 245)),
            (horizon, inner.bottom(), Color32::from_rgb(61, 68, 94)),
        ] {
            let clip = Rect::from_min_max(
                Pos2::new(inner.left(), top),
                Pos2::new(inner.right(), bottom),
            );
            scene.with_clip_rect(clip).circle_filled(
                inner.center(),
                radius,
                crate::viewport::blended_color(source, bg, mode),
            );
        }
    }
    painter.rect_stroke(
        rect,
        9.0,
        Stroke::new(if active { 2.0 } else { 1.0 }, border),
        egui::StrokeKind::Inside,
    );
}

fn border_shadow(ui: &mut egui::Ui, state: &mut EditorState) {
    if state.selected().is_none() {
        ui.label("Select a layer in the timeline first.");
        return;
    }
    let before = state.edit_snapshot(ui);
    let playhead_sec = state.playhead_sec;
    let mut tab = state.border_shadow_tab;
    let mut curve_open = state.border_shadow_curve_open;
    let mut trim_target = state.stroke_trim_target;
    let mut changed = false;
    let mut status_message = None;
    let mut go_back = false;
    let Some(layer) = state.selected_mut() else {
        return;
    };
    let shell_height = border_shadow_shell_height(
        tab,
        layer.border_added,
        trim_target != StrokeTrimTarget::None,
        curve_open,
        !layer.border_shadow_keyframes.is_empty(),
    );
    let shell_size = Vec2::new(ui.available_width(), shell_height);
    ui.allocate_ui_with_layout(
        shell_size,
        egui::Layout::left_to_right(Align::Min),
        |shell| {
            let content_item_spacing_x = shell.spacing().item_spacing.x;
            shell.spacing_mut().item_spacing.x = 0.0;
            let rail_height = shell_size.y;
            let rail_width = BORDER_SHADOW_LEFT_RAIL_WIDTH;
            let subrail_width = BORDER_SHADOW_RIGHT_RAIL_WIDTH;
            let rail_rect = shell
                .allocate_exact_size(Vec2::new(rail_width, rail_height), Sense::hover())
                .0;
            paint_bs_rail_background(shell.painter(), rail_rect);
            let rail_buttons = [
                (BorderRailIcon::Back, "Back to Layer Actions"),
                (
                    BorderRailIcon::Keyframe,
                    "Add / Remove Border & Shadow Keyframe",
                ),
                (BorderRailIcon::Curve, "Easing / Curve"),
            ];
            for (index, (icon, tooltip)) in rail_buttons.into_iter().enumerate() {
                let button_rect = Rect::from_min_size(
                    Pos2::new(
                        rail_rect.left() + 5.0,
                        rail_rect.top() + 9.0 + index as f32 * 38.0,
                    ),
                    Vec2::splat(28.0),
                );
                let response = paint_bs_rail_button(
                    shell,
                    button_rect,
                    icon,
                    match icon {
                        BorderRailIcon::Keyframe => layer
                            .border_shadow_keyframes
                            .iter()
                            .any(|frame| (frame.time_sec - playhead_sec).abs() < 0.015),
                        BorderRailIcon::Curve => curve_open,
                        BorderRailIcon::Back | BorderRailIcon::More => false,
                    },
                );
                if response.on_hover_text(tooltip).clicked() {
                    match icon {
                        BorderRailIcon::Back => go_back = true,
                        BorderRailIcon::Keyframe => {
                            let frame_index = layer
                                .border_shadow_keyframes
                                .iter()
                                .position(|frame| (frame.time_sec - playhead_sec).abs() < 0.015);
                            if let Some(index) = frame_index {
                                layer.border_shadow_keyframes.remove(index);
                                status_message = Some("Removed keyframe".to_owned());
                            } else {
                                layer.border_shadow_keyframes.push(BorderShadowKeyframe {
                                    time_sec: playhead_sec,
                                    tab,
                                });
                                layer.border_shadow_keyframes.sort_by(|left, right| {
                                    left.time_sec.total_cmp(&right.time_sec)
                                });
                                status_message = Some("Keyframe added".to_owned());
                            }
                            changed = true;
                        }
                        BorderRailIcon::Curve => curve_open = !curve_open,
                        BorderRailIcon::More => {}
                    }
                }
            }

            shell.add_space(BORDER_SHADOW_RAIL_GAP);
            let main_width = border_shadow_main_width(shell_size.x);
            shell.allocate_ui_with_layout(
                Vec2::new(main_width, rail_height),
                egui::Layout::top_down(Align::Min),
                |main| {
                    main.spacing_mut().item_spacing.x = content_item_spacing_x;
                    main.set_width(main_width);
                    if !layer.border_shadow_keyframes.is_empty() {
                        draw_bs_keyframe_strip(main, layer, &mut changed, &mut status_message);
                        main.add_space(10.0);
                    }
                    if curve_open {
                        draw_bs_curve_panel(main, layer, &mut changed, &mut status_message);
                        main.add_space(10.0);
                    }
                    main.push_id(("border-shadow-pane", tab as u8), |main| match tab {
                        BorderShadowTab::Stroke => {
                            draw_stroke_pane(main, layer, &mut trim_target, &mut changed);
                        }
                        BorderShadowTab::Border => {
                            draw_border_pane(main, layer, &mut changed);
                        }
                        BorderShadowTab::Shadow => {
                            draw_shadow_pane(main, layer, &mut changed);
                        }
                    });
                },
            );
            shell.add_space(BORDER_SHADOW_RAIL_GAP);

            let subrail_rect = shell
                .allocate_exact_size(Vec2::new(subrail_width, rail_height), Sense::hover())
                .0;
            paint_bs_rail_background(shell.painter(), subrail_rect);
            for (index, (new_tab, tooltip)) in [
                (BorderShadowTab::Stroke, "Stroke / Outline"),
                (BorderShadowTab::Border, "Border"),
                (BorderShadowTab::Shadow, "Shadow"),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = Rect::from_min_size(
                    Pos2::new(
                        subrail_rect.left() + 5.0,
                        subrail_rect.top() + 9.0 + index as f32 * 44.0,
                    ),
                    Vec2::new(34.0, 36.0),
                );
                let response = paint_bs_subtab(shell, rect, new_tab, tab == new_tab);
                if response.on_hover_text(tooltip).clicked() {
                    tab = new_tab;
                }
            }
        },
    );
    state.border_shadow_tab = tab;
    state.border_shadow_curve_open = curve_open;
    state.stroke_trim_target = trim_target;
    if go_back {
        state.tab = InspectorTab::LayerActions;
    }
    if let Some(message) = status_message {
        state.status = Some(message);
    }
    if changed {
        state.record_edit(ui, before);
        state.dirty = true;
    }
}

fn border_shadow_shell_height(
    tab: BorderShadowTab,
    border_added: bool,
    trim_open: bool,
    curve_open: bool,
    has_keyframes: bool,
) -> f32 {
    let pane_height: f32 = match tab {
        BorderShadowTab::Stroke => 143.0 + if trim_open { 72.0 } else { 0.0 },
        BorderShadowTab::Border if border_added => 149.0,
        BorderShadowTab::Border => 38.0,
        BorderShadowTab::Shadow => 143.0,
    };
    let curve_height = if curve_open { 128.0 } else { 0.0 };
    let keyframe_height = if has_keyframes { 42.0 } else { 0.0 };
    (pane_height + curve_height + keyframe_height).max(260.0)
}

const BORDER_SHADOW_LEFT_RAIL_WIDTH: f32 = 38.0;
const BORDER_SHADOW_RIGHT_RAIL_WIDTH: f32 = 44.0;
const BORDER_SHADOW_RAIL_GAP: f32 = 8.0;
const BORDER_SHADOW_STYLE_GAP: f32 = 4.0;
const BORDER_SHADOW_STYLE_SEPARATOR: f32 = 6.0;
const BORDER_SHADOW_CURVE_GAP: f32 = 4.0;

fn border_shadow_main_width(shell_width: f32) -> f32 {
    (shell_width
        - BORDER_SHADOW_LEFT_RAIL_WIDTH
        - BORDER_SHADOW_RIGHT_RAIL_WIDTH
        - 2.0 * BORDER_SHADOW_RAIL_GAP)
        .max(0.0)
}

fn border_shadow_style_button_width(available_width: f32) -> f32 {
    ((available_width - BORDER_SHADOW_STYLE_SEPARATOR - 6.0 * BORDER_SHADOW_STYLE_GAP) / 6.0)
        .max(0.0)
}

fn border_shadow_curve_button_width(available_width: f32) -> f32 {
    ((available_width - 3.0 * BORDER_SHADOW_CURVE_GAP) / 4.0).max(0.0)
}

fn border_position_button_width(available_width: f32) -> f32 {
    ((available_width - 2.0 * BORDER_SHADOW_STYLE_GAP) / 3.0).max(0.0)
}

#[derive(Clone, Copy)]
enum BorderRailIcon {
    Back,
    Keyframe,
    Curve,
    More,
}

fn paint_bs_rail_background(painter: &egui::Painter, rect: Rect) {
    let palette = theme::palette();
    painter.rect_filled(rect, 10.0, palette.card);
    painter.rect_stroke(
        rect,
        10.0,
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
}

fn paint_bs_rail_button(
    ui: &mut egui::Ui,
    rect: Rect,
    icon: BorderRailIcon,
    active: bool,
) -> egui::Response {
    let palette = theme::palette();
    let response = ui.interact(
        rect,
        ui.make_persistent_id(("inspector-action-rail", icon as u8)),
        Sense::click(),
    );
    let color = if active || response.hovered() {
        palette.accent
    } else {
        palette.text_muted
    };
    if active {
        ui.painter().rect_filled(rect, 7.0, palette.accent_soft);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 7.0, palette.surface_hover);
    }
    let icon = match icon {
        BorderRailIcon::Back => Icon::ArrowLeft,
        BorderRailIcon::Keyframe => Icon::Keyframe,
        BorderRailIcon::Curve => Icon::Curve,
        BorderRailIcon::More => Icon::More,
    };
    widgets::paint_icon(ui.painter(), icon, rect.shrink(7.0), color);
    response
}

fn paint_bs_subtab(
    ui: &mut egui::Ui,
    rect: Rect,
    tab: BorderShadowTab,
    active: bool,
) -> egui::Response {
    let palette = theme::palette();
    let response = ui.interact(
        rect,
        ui.make_persistent_id(("border-shadow-subtab", tab as u8)),
        Sense::click(),
    );
    if active {
        ui.painter().rect_filled(rect, 8.0, palette.nav_active_bg);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 8.0, palette.surface_hover);
    }
    if active {
        ui.painter().rect_stroke(
            rect,
            8.0,
            Stroke::new(1.0, palette.accent_dark),
            egui::StrokeKind::Inside,
        );
    }
    let color = if active || response.hovered() {
        palette.accent
    } else {
        palette.text_muted
    };
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(18.0));
    match tab {
        BorderShadowTab::Stroke => {
            ui.painter()
                .circle_stroke(icon_rect.center(), 7.0, Stroke::new(1.7, color));
            ui.painter().line_segment(
                [
                    Pos2::new(icon_rect.center().x + 3.0, icon_rect.center().y - 6.0),
                    Pos2::new(icon_rect.center().x + 6.0, icon_rect.center().y - 6.0),
                ],
                Stroke::new(1.7, color),
            );
            ui.painter().line_segment(
                [
                    Pos2::new(icon_rect.center().x + 6.0, icon_rect.center().y - 6.0),
                    Pos2::new(icon_rect.center().x + 6.0, icon_rect.center().y - 3.0),
                ],
                Stroke::new(1.7, color),
            );
        }
        BorderShadowTab::Border => {
            ui.painter().rect_stroke(
                Rect::from_center_size(icon_rect.center(), Vec2::splat(14.0)),
                2.0,
                Stroke::new(1.7, color),
                egui::StrokeKind::Inside,
            );
        }
        BorderShadowTab::Shadow => {
            let front =
                Rect::from_center_size(icon_rect.center() - Vec2::new(1.0, 1.0), Vec2::splat(12.0));
            ui.painter().rect_stroke(
                front,
                2.0,
                Stroke::new(1.6, color),
                egui::StrokeKind::Inside,
            );
            ui.painter().line_segment(
                [
                    Pos2::new(front.right() - 2.0, front.bottom()),
                    Pos2::new(front.right() + 3.0, front.bottom() + 4.0),
                ],
                Stroke::new(1.6, color),
            );
            ui.painter().line_segment(
                [
                    Pos2::new(front.right() + 3.0, front.bottom() + 4.0),
                    Pos2::new(front.right() + 3.0, front.bottom()),
                ],
                Stroke::new(1.6, color),
            );
        }
    }
    response
}

fn draw_bs_keyframe_strip(
    ui: &mut egui::Ui,
    layer: &mut Layer,
    changed: &mut bool,
    status_message: &mut Option<String>,
) {
    let palette = theme::palette();
    egui::Frame::NONE
        .fill(palette.card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(7.0)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let count = layer.border_shadow_keyframes.len();
                ui.label(
                    egui::RichText::new(format!(
                        "{count} keyframe{}",
                        if count == 1 { "" } else { "s" }
                    ))
                    .size(10.5)
                    .color(palette.text_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Clear").clicked() {
                        layer.border_shadow_keyframes.clear();
                        *changed = true;
                        *status_message = Some("Cleared keyframes".to_owned());
                    }
                });
            });
        });
}

fn draw_bs_curve_panel(
    ui: &mut egui::Ui,
    layer: &mut Layer,
    changed: &mut bool,
    status_message: &mut Option<String>,
) {
    let palette = theme::palette();
    egui::Frame::NONE
        .fill(palette.card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(8.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            let header_width = ui.available_width();
            let (heading, heading_size, easing_size) = if header_width < 110.0 {
                ("Curve", 10.5, 10.0)
            } else if header_width < 145.0 {
                ("Border & Shadow Curve", 8.0, 9.0)
            } else {
                ("Border & Shadow Curve", 10.5, 10.0)
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    egui::RichText::new(heading)
                        .size(heading_size)
                        .color(palette.text)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(border_shadow_easing_label(layer.border_shadow_easing))
                            .size(easing_size)
                            .color(palette.accent),
                    );
                });
            });
            ui.add_space(5.0);
            let (graph, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
            ui.painter().rect_filled(graph, 6.0, palette.canvas);
            ui.painter().rect_stroke(
                graph,
                6.0,
                Stroke::new(1.0, palette.border),
                egui::StrokeKind::Inside,
            );
            let plot = graph.shrink2(Vec2::new(10.0, 6.0));
            ui.painter().line_segment(
                [Pos2::new(plot.left(), plot.bottom()), plot.right_bottom()],
                Stroke::new(1.0, palette.border),
            );
            ui.painter().line_segment(
                [plot.left_bottom(), plot.left_top()],
                Stroke::new(1.0, palette.border),
            );
            let points = (0..=24).map(|step| {
                let t = step as f32 / 24.0;
                let value = easing_value(layer.border_shadow_easing, t);
                Pos2::new(
                    plot.left() + t * plot.width(),
                    plot.bottom() - value * plot.height(),
                )
            });
            ui.painter().add(egui::Shape::line(
                points.collect(),
                Stroke::new(2.2, palette.accent),
            ));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let button_width = border_shadow_curve_button_width(ui.available_width());
                for (easing, label) in [
                    (BorderShadowEasing::Linear, "Linear"),
                    (BorderShadowEasing::EaseIn, "Ease In"),
                    (BorderShadowEasing::EaseOut, "Ease Out"),
                    (BorderShadowEasing::EaseInOut, "In-Out"),
                ] {
                    let active = layer.border_shadow_easing == easing;
                    let display_label = if button_width < 30.0 {
                        match easing {
                            BorderShadowEasing::Linear => "Linear",
                            BorderShadowEasing::EaseIn => "Ease\nIn",
                            BorderShadowEasing::EaseOut => "Ease\nOut",
                            BorderShadowEasing::EaseInOut => "In-\nOut",
                        }
                    } else {
                        label
                    };
                    let font_size = if button_width < 26.0 { 8.0 } else { 9.0 };
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(button_width, 24.0), Sense::click());
                    ui.painter().rect_filled(
                        rect,
                        5.0,
                        if active {
                            Color32::from_rgba_unmultiplied(0, 242, 169, 40)
                        } else {
                            Color32::from_rgb(37, 44, 63)
                        },
                    );
                    ui.painter().rect_stroke(
                        rect,
                        5.0,
                        Stroke::new(
                            1.0,
                            if active {
                                palette.accent_soft
                            } else {
                                palette.border
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        display_label,
                        egui::FontId::proportional(font_size),
                        if active {
                            palette.accent
                        } else {
                            palette.text_muted
                        },
                    );
                    if response.on_hover_text(label).clicked() && !active {
                        layer.border_shadow_easing = easing;
                        *changed = true;
                        *status_message =
                            Some(format!("Curve: {}", border_shadow_easing_label(easing)));
                    }
                    if easing != BorderShadowEasing::EaseInOut {
                        ui.add_space(BORDER_SHADOW_CURVE_GAP);
                    }
                }
            });
        });
}

fn draw_stroke_pane(
    ui: &mut egui::Ui,
    layer: &mut Layer,
    trim_target: &mut StrokeTrimTarget,
    changed: &mut bool,
) {
    let small = ui.clip_rect().height() < 160.;
    ui.horizontal(|ui| {
        let mut color = color_from_bytes(layer.stroke_color);
        if draw_bs_color_swatch(ui, &mut color).changed() {
            layer.stroke_color = color_to_bytes(color);
            *changed = true;
        }
        ui.label(
            egui::RichText::new("Stroke")
                .size(13.0)
                .strong()
                .color(theme::palette().text),
        );
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            *changed |= draw_bs_toggle(ui, "Toggle Stroke", &mut layer.stroke_enabled);
        });
    });
    if !small {
        ui.add_space(10.0);
    }
    *changed |= draw_bs_ruler(
        ui,
        &mut layer.stroke_width,
        BsRulerOptions {
            id: "stroke-width",
            label: None,
            min: 0.0,
            max: 40.0,
            step: 0.5,
            decimals: 1,
            suffix: "",
        },
    );
    if !small {
        ui.add_space(10.0);
    }
    draw_bs_style_row(ui, layer, changed);
    if !small {
        ui.add_space(8.0);
    }
    ui.horizontal(|ui| {
        let button_width = ((ui.available_width() - 8.0) / 2.0).max(40.0);
        for (target, label) in [
            (StrokeTrimTarget::Start, "Start"),
            (StrokeTrimTarget::End, "End"),
        ] {
            let active = *trim_target == target;
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(button_width, if small { 24. } else { 30. }),
                Sense::click(),
            );
            paint_bs_button(ui.painter(), rect, label, active, false);
            if response.clicked() {
                *trim_target = if active {
                    StrokeTrimTarget::None
                } else {
                    target
                };
            }
        }
    });
    if *trim_target != StrokeTrimTarget::None {
        ui.add_space(6.0);
        egui::Frame::NONE
            .fill(theme::palette().card)
            .stroke(Stroke::new(1.0, theme::palette().border))
            .corner_radius(7.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                let (label, value) = match trim_target {
                    StrokeTrimTarget::Start => ("Start Trim", &mut layer.stroke_start),
                    StrokeTrimTarget::End => ("End Trim", &mut layer.stroke_end),
                    StrokeTrimTarget::None => unreachable!(),
                };
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(label)
                            .size(10.5)
                            .color(theme::palette().text_muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", *value))
                                .monospace()
                                .size(10.0)
                                .color(theme::palette().accent),
                        );
                    });
                });
                ui.add_space(5.0);
                *changed |= draw_bs_ruler(
                    ui,
                    value,
                    BsRulerOptions {
                        id: "stroke-trim",
                        label: None,
                        min: 0.0,
                        max: 100.0,
                        step: 1.0,
                        decimals: 0,
                        suffix: "%",
                    },
                );
            });
    }
}

fn draw_bs_style_row(ui: &mut egui::Ui, layer: &mut Layer, changed: &mut bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let button_width = border_shadow_style_button_width(ui.available_width());
        for (index, cap) in [StrokeCap::Butt, StrokeCap::Round, StrokeCap::Square]
            .into_iter()
            .enumerate()
        {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(button_width, 30.0), Sense::click());
            paint_bs_style_button(ui.painter(), rect, layer.stroke_cap == cap, cap, None);
            if response.clicked() && layer.stroke_cap != cap {
                layer.stroke_cap = cap;
                *changed = true;
            }
            if index < 2 {
                ui.add_space(BORDER_SHADOW_STYLE_GAP);
            }
        }
        ui.add_space(BORDER_SHADOW_STYLE_GAP);
        ui.add_space(BORDER_SHADOW_STYLE_SEPARATOR);
        ui.add_space(BORDER_SHADOW_STYLE_GAP);
        for (index, join) in [StrokeJoin::Bevel, StrokeJoin::Round, StrokeJoin::Miter]
            .into_iter()
            .enumerate()
        {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(button_width, 30.0), Sense::click());
            paint_bs_style_button(
                ui.painter(),
                rect,
                layer.stroke_join == join,
                StrokeCap::Round,
                Some(join),
            );
            if response.clicked() && layer.stroke_join != join {
                layer.stroke_join = join;
                *changed = true;
            }
            if index < 2 {
                ui.add_space(BORDER_SHADOW_STYLE_GAP);
            }
        }
    });
}

fn paint_bs_style_button(
    painter: &egui::Painter,
    rect: Rect,
    active: bool,
    cap: StrokeCap,
    join: Option<StrokeJoin>,
) {
    let palette = theme::palette();
    painter.rect_filled(
        rect,
        6.0,
        if active {
            palette.accent_soft
        } else {
            palette.surface
        },
    );
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(
            1.0,
            if active {
                palette.accent
            } else {
                palette.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    let color = if active {
        palette.accent
    } else {
        palette.text_muted
    };
    let horizontal_scale = (rect.width() / 30.0).min(1.0);
    if let Some(join) = join {
        let left = Pos2::new(rect.left() + 7.0 * horizontal_scale, rect.bottom() - 7.0);
        let corner = Pos2::new(rect.left() + rect.width() * 0.48, rect.top() + 8.0);
        let right = Pos2::new(rect.right() - 7.0 * horizontal_scale, rect.top() + 8.0);
        painter.line_segment([left, corner], Stroke::new(3.0, color));
        painter.line_segment([corner, right], Stroke::new(3.0, color));
        match join {
            StrokeJoin::Round => {
                painter.circle_filled(corner, 2.0, color);
            }
            StrokeJoin::Bevel => {
                painter.line_segment(
                    [corner + Vec2::new(-2.0, 2.0), corner + Vec2::new(2.0, 2.0)],
                    Stroke::new(1.5, color),
                );
            }
            StrokeJoin::Miter => {}
        }
    } else {
        let y = rect.center().y;
        let (left, right) = match cap {
            StrokeCap::Butt => (
                rect.left() + 5.0 * horizontal_scale,
                rect.right() - 5.0 * horizontal_scale,
            ),
            StrokeCap::Round => (
                rect.left() + 8.0 * horizontal_scale,
                rect.right() - 8.0 * horizontal_scale,
            ),
            StrokeCap::Square => (
                rect.left() + 7.0 * horizontal_scale,
                rect.right() - 7.0 * horizontal_scale,
            ),
        };
        painter.line_segment(
            [Pos2::new(left, y), Pos2::new(right, y)],
            Stroke::new(4.0, color),
        );
        match cap {
            StrokeCap::Butt => {}
            StrokeCap::Round => {
                painter.circle_filled(Pos2::new(left, y), 2.0, color);
                painter.circle_filled(Pos2::new(right, y), 2.0, color);
            }
            StrokeCap::Square => {
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(left - 2.0, y - 2.0),
                        Pos2::new(right + 2.0, y + 2.0),
                    ),
                    0.0,
                    color,
                );
            }
        }
    }
}

fn draw_border_pane(ui: &mut egui::Ui, layer: &mut Layer, changed: &mut bool) {
    if !layer.border_added {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
        paint_bs_button(ui.painter(), rect, "+  Add Border", false, false);
        if response.clicked() {
            layer.border_added = true;
            layer.border_enabled = true;
            *changed = true;
        }
        return;
    }
    ui.horizontal(|ui| {
        let mut color = color_from_bytes(layer.border_color);
        if draw_bs_color_swatch(ui, &mut color).changed() {
            layer.border_color = color_to_bytes(color);
            *changed = true;
        }
        ui.label(
            egui::RichText::new("Border")
                .size(13.0)
                .strong()
                .color(theme::palette().text),
        );
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            *changed |= draw_bs_toggle(ui, "Toggle Border", &mut layer.border_enabled);
        });
    });
    ui.add_space(10.0);
    *changed |= draw_bs_ruler(
        ui,
        &mut layer.border_width,
        BsRulerOptions {
            id: "border-width",
            label: Some("Width"),
            min: 0.0,
            max: 30.0,
            step: 1.0,
            decimals: 0,
            suffix: "",
        },
    );
    ui.add_space(10.0);
    draw_bs_border_position(ui, layer, changed);
    ui.add_space(10.0);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
    paint_bs_button(ui.painter(), rect, "Remove Border", false, true);
    if response.clicked() {
        layer.border_added = false;
        *changed = true;
    }
}

fn draw_bs_border_position(ui: &mut egui::Ui, layer: &mut Layer, changed: &mut bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let width = border_position_button_width(ui.available_width());
        for position in [
            BorderPosition::Inside,
            BorderPosition::Center,
            BorderPosition::Outside,
        ] {
            let label = match position {
                BorderPosition::Inside => "Inside",
                BorderPosition::Center => "Center",
                BorderPosition::Outside => "Outside",
            };
            let active = layer.border_position == position;
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
            paint_bs_button(ui.painter(), rect, label, active, false);
            if response.clicked() && !active {
                layer.border_position = position;
                *changed = true;
            }
            if position != BorderPosition::Outside {
                ui.add_space(BORDER_SHADOW_STYLE_GAP);
            }
        }
    });
}

fn draw_bs_color_swatch(ui: &mut egui::Ui, color: &mut Color32) -> egui::Response {
    let interact_size = ui.spacing().interact_size;
    ui.spacing_mut().interact_size = Vec2::splat(24.0);
    let response = ui.color_edit_button_srgba(color);
    ui.spacing_mut().interact_size = interact_size;
    response
}

fn draw_shadow_pane(ui: &mut egui::Ui, layer: &mut Layer, changed: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Shadow")
                .size(13.0)
                .strong()
                .color(theme::palette().text),
        );
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            *changed |= draw_bs_toggle(ui, "Toggle Shadow", &mut layer.shadow_enabled);
        });
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        draw_bs_label_pill(ui, "Color", true);
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            let mut color = color_from_bytes(layer.shadow_color);
            if draw_bs_color_swatch(ui, &mut color).changed() {
                layer.shadow_color = color_to_bytes(color);
                *changed = true;
            }
            ui.label(
                egui::RichText::new(format!(
                    "#{:02X}{:02X}{:02X}",
                    layer.shadow_color[0], layer.shadow_color[1], layer.shadow_color[2]
                ))
                .monospace()
                .size(10.5)
                .color(theme::palette().text_muted),
            );
        });
    });
    ui.add_space(8.0);
    *changed |= draw_bs_ruler(
        ui,
        &mut layer.shadow_size,
        BsRulerOptions {
            id: "shadow-size",
            label: Some("Size"),
            min: 0.0,
            max: 40.0,
            step: 1.0,
            decimals: 0,
            suffix: "",
        },
    );
    ui.add_space(8.0);
    *changed |= draw_bs_ruler(
        ui,
        &mut layer.shadow_alpha,
        BsRulerOptions {
            id: "shadow-alpha",
            label: Some("Alpha"),
            min: 0.0,
            max: 1.0,
            step: 0.01,
            decimals: 0,
            suffix: "%",
        },
    );
}

fn draw_bs_label_pill(ui: &mut egui::Ui, label: &str, mint: bool) {
    let palette = theme::palette();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 30.0), Sense::hover());
    ui.painter().rect_filled(rect, 6.0, palette.surface);
    ui.painter().rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        if mint { palette.accent } else { palette.text },
    );
}

fn draw_bs_toggle(ui: &mut egui::Ui, id: &str, enabled: &mut bool) -> bool {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(42.0, 23.0), Sense::click());
    if response.clicked() {
        *enabled = !*enabled;
    }
    ui.painter().rect_filled(
        rect,
        12.0,
        if *enabled {
            palette.toggle_on
        } else {
            palette.surface_hover
        },
    );
    let thumb_x = if *enabled {
        rect.right() - 11.5
    } else {
        rect.left() + 11.5
    };
    ui.painter()
        .circle_filled(Pos2::new(thumb_x, rect.center().y), 9.0, palette.panel);
    let clicked = response.clicked();
    response.on_hover_text(id);
    clicked
}

struct BsRulerOptions<'a> {
    id: &'a str,
    label: Option<&'a str>,
    min: f32,
    max: f32,
    step: f32,
    decimals: usize,
    suffix: &'a str,
}

fn draw_bs_ruler(ui: &mut egui::Ui, value: &mut f32, options: BsRulerOptions<'_>) -> bool {
    let palette = theme::palette();
    let mut changed = false;
    ui.horizontal(|ui| {
        if let Some(label) = options.label {
            draw_bs_label_pill(ui, label, false);
        }
        let value_width = 48.0;
        let ruler_width = (ui.available_width() - value_width - 8.0).max(36.0);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ruler_width, 32.0), Sense::click_and_drag());
        ui.painter().rect_filled(rect, 5.0, palette.input_bg);
        let tick_color = palette.text_dim;
        let mut x = rect.left() + 2.0;
        let mut tick = 0;
        while x < rect.right() - 2.0 {
            let tick_height = if tick % 5 == 0 { 20.0 } else { 14.0 };
            ui.painter().line_segment(
                [
                    Pos2::new(x, rect.center().y - tick_height * 0.5),
                    Pos2::new(x, rect.center().y + tick_height * 0.5),
                ],
                Stroke::new(1.0, tick_color),
            );
            x += 5.0;
            tick += 1;
        }
        let fraction = ((*value - options.min) / (options.max - options.min).max(f32::EPSILON))
            .clamp(0.0, 1.0);
        let needle_x = rect.left() + fraction * rect.width();
        ui.painter().line_segment(
            [
                Pos2::new(needle_x, rect.top() + 2.0),
                Pos2::new(needle_x, rect.bottom() - 2.0),
            ],
            Stroke::new(2.0, palette.accent),
        );
        if response.clicked() || response.dragged() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let fraction = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                let raw = options.min + fraction * (options.max - options.min);
                let snapped = (raw / options.step).round() * options.step;
                let next = snapped.clamp(options.min, options.max);
                if (*value - next).abs() > f32::EPSILON {
                    *value = next;
                    changed = true;
                }
            }
        }
        response.on_hover_text(options.id);
        let (value_rect, _) = ui.allocate_exact_size(Vec2::new(value_width, 30.0), Sense::hover());
        ui.painter().rect_filled(value_rect, 6.0, palette.input_bg);
        ui.painter().rect_stroke(
            value_rect,
            6.0,
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            value_rect.center(),
            Align2::CENTER_CENTER,
            format!(
                "{:.*}{}",
                options.decimals,
                *value
                    * if options.suffix == "%" && options.max <= 1.0 {
                        100.0
                    } else {
                        1.0
                    },
                options.suffix,
            ),
            egui::FontId::monospace(11.5),
            palette.text,
        );
    });
    changed
}

fn paint_bs_button(painter: &egui::Painter, rect: Rect, label: &str, active: bool, danger: bool) {
    let palette = theme::palette();
    painter.rect_filled(
        rect,
        7.0,
        if active {
            palette.accent_soft
        } else {
            palette.surface
        },
    );
    painter.rect_stroke(
        rect,
        7.0,
        Stroke::new(
            1.0,
            if active {
                palette.accent
            } else {
                palette.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.5),
        if danger {
            palette.danger
        } else if active {
            palette.accent
        } else {
            palette.text
        },
    );
}

fn border_shadow_easing_label(easing: BorderShadowEasing) -> &'static str {
    match easing {
        BorderShadowEasing::Linear => "Linear",
        BorderShadowEasing::EaseIn => "Ease In",
        BorderShadowEasing::EaseOut => "Ease Out",
        BorderShadowEasing::EaseInOut => "In-Out",
    }
}

fn easing_value(easing: BorderShadowEasing, t: f32) -> f32 {
    easing.sample(t)
}

const INSPECTOR_ACTION_RAIL_WIDTH: f32 = 38.0;
const INSPECTOR_RAIL_GAP: f32 = 8.0;

fn inspector_panel_height(
    base: f32,
    has_keyframes: bool,
    curve_open: bool,
    more_open: bool,
) -> f32 {
    base + if has_keyframes { 38.0 } else { 0.0 }
        + if curve_open { 132.0 } else { 0.0 }
        + if more_open { 72.0 } else { 0.0 }
}

fn paint_panel_subtab(
    ui: &mut egui::Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    icon: Icon,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let palette = theme::palette();
    let response = ui.interact(rect, ui.make_persistent_id(id), Sense::click());
    if active || response.hovered() {
        ui.painter().rect_filled(
            rect,
            8.0,
            if active {
                palette.nav_active_bg
            } else {
                palette.surface_hover
            },
        );
    }
    if active {
        ui.painter().rect_stroke(
            rect,
            8.0,
            Stroke::new(1.0, palette.accent_dark),
            egui::StrokeKind::Inside,
        );
    }
    widgets::paint_icon(
        ui.painter(),
        icon,
        rect.shrink(8.0),
        if active || response.hovered() {
            palette.accent_dark
        } else {
            palette.text_muted
        },
    );
    response.on_hover_text(tooltip)
}

fn draw_keyframe_strip<T>(
    ui: &mut egui::Ui,
    keyframes: &mut Vec<T>,
    time_of: impl Fn(&T) -> Option<f32>,
) -> bool {
    let times: Vec<_> = keyframes
        .iter()
        .enumerate()
        .filter_map(|(i, k)| time_of(k).map(|t| (i, t)))
        .collect();
    if times.is_empty() {
        return false;
    }
    let palette = theme::palette();
    let mut changed = false;
    egui::Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(7.0)
        .inner_margin(egui::Margin::symmetric(7, 5))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!("{} keyframes", times.len()))
                        .size(10.0)
                        .color(palette.text_muted),
                );
                for (index, time_sec) in times {
                    if ui
                        .small_button(format!("{time_sec:.2}s ×"))
                        .on_hover_text("Remove this keyframe")
                        .clicked()
                    {
                        keyframes.remove(index);
                        changed = true;
                        break;
                    }
                }
                if ui.small_button("Clear").clicked() {
                    keyframes.retain(|key| time_of(key).is_none());
                    changed = true;
                }
            });
        });
    changed
}

fn draw_easing_panel(ui: &mut egui::Ui, title: &str, easing: &mut BorderShadowEasing) -> bool {
    let palette = theme::palette();
    let old = *easing;
    egui::Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(8.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .size(10.5)
                        .strong()
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(border_shadow_easing_label(*easing))
                            .size(10.0)
                            .color(palette.accent_dark),
                    );
                });
            });
            let (graph, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
            ui.painter().rect_filled(graph, 5.0, palette.canvas);
            ui.painter().rect_stroke(
                graph,
                5.0,
                Stroke::new(1.0, palette.border),
                egui::StrokeKind::Inside,
            );
            ui.painter().line_segment(
                [
                    graph.left_bottom() + Vec2::new(7.0, -6.0),
                    graph.right_top() - Vec2::new(7.0, -6.0),
                ],
                Stroke::new(1.0, palette.border),
            );
            let points = (0..=24)
                .map(|step| {
                    let t = step as f32 / 24.0;
                    Pos2::new(
                        graph.left() + 7.0 + t * (graph.width() - 14.0),
                        graph.bottom()
                            - 6.0
                            - easing_value(*easing, t).clamp(0.0, 1.0) * (graph.height() - 12.0),
                    )
                })
                .collect();
            ui.painter()
                .add(egui::Shape::line(points, Stroke::new(2.0, palette.accent)));
            ui.horizontal(|ui| {
                for (mode, label) in [
                    (BorderShadowEasing::Linear, "Linear"),
                    (BorderShadowEasing::EaseIn, "Ease In"),
                    (BorderShadowEasing::EaseOut, "Ease Out"),
                    (BorderShadowEasing::EaseInOut, "In-Out"),
                ] {
                    if widgets::surface_button(ui, label, *easing == mode).clicked() {
                        *easing = mode;
                    }
                }
            });
        });
    *easing != old
}

fn toggle_transform_keyframe(
    layer: &mut Layer,
    time_sec: f32,
    channel: crate::animation::Channel,
    fps: f32,
) {
    let time_sec = (time_sec * fps).round() / fps;
    if let Some(index) = layer
        .transform_keyframes
        .iter()
        .position(|frame| frame.channel == channel && (frame.time_sec - time_sec).abs() < 0.5 / fps)
    {
        layer.transform_keyframes.remove(index);
    } else {
        layer.transform_keyframes.push(TransformKeyframe {
            time_sec,
            channel,
            curve: None,
            shape: layer.shape.clone(),
            position: layer.position,
            z: layer.z,
            scale: layer.scale,
            rotation: layer.rotation,
            skew_x: layer.skew_x,
            skew_y: layer.skew_y,
            aspect_lock: layer.aspect_lock,
        });
        layer
            .transform_keyframes
            .sort_by(|left, right| left.time_sec.total_cmp(&right.time_sec));
    }
}

fn toggle_scalar_keyframe(keyframes: &mut Vec<ScalarKeyframe>, time_sec: f32, value: f32) {
    if let Some(index) = keyframes
        .iter()
        .position(|frame| (frame.time_sec - time_sec).abs() < 0.015)
    {
        keyframes.remove(index);
    } else {
        keyframes.push(ScalarKeyframe { time_sec, value });
        keyframes.sort_by(|left, right| left.time_sec.total_cmp(&right.time_sec));
    }
}

fn reset_transform_tab(layer: &mut Layer, tab: TransformSubTab) {
    match tab {
        TransformSubTab::Position => {
            layer.position = [0.5, 0.5];
            layer.z = 0.0;
        }
        TransformSubTab::Rotation => layer.rotation = 0.0,
        TransformSubTab::Scale => layer.scale = [0.32, 0.32],
        TransformSubTab::Skew => {
            layer.skew_x = 0.0;
            layer.skew_y = 0.0;
        }
    }
}

fn reset_all_transform(layer: &mut Layer) {
    layer.position = [0.5, 0.5];
    layer.z = 0.0;
    layer.scale = [0.32, 0.32];
    layer.rotation = 0.0;
    layer.skew_x = 0.0;
    layer.skew_y = 0.0;
    layer.aspect_lock = true;
}

fn inline_icon_button(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    icon: Icon,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let palette = theme::palette();
    let (slot, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.), Sense::hover());
    let rect = Rect::from_center_size(slot.center(), Vec2::splat(30.));
    let response = ui.interact(rect, ui.make_persistent_id(id), Sense::click());
    ui.painter().rect_filled(
        rect,
        6.0,
        if active {
            palette.accent_soft
        } else if response.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        },
    );
    ui.painter().rect_stroke(
        rect,
        6.0,
        Stroke::new(
            1.0,
            if active {
                palette.accent_dark
            } else {
                palette.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    widgets::paint_icon(
        ui.painter(),
        icon,
        rect.shrink(7.0),
        if active || response.hovered() {
            palette.accent_dark
        } else {
            palette.text_muted
        },
    );
    response.on_hover_text(tooltip)
}

fn draw_transform_value_chip(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    value: &mut f32,
    display_scale: f32,
    range: std::ops::RangeInclusive<f32>,
    active: bool,
) -> bool {
    let palette = theme::palette();
    let old = *value;
    let width = ui.available_width().max(0.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
    let response = ui.interact(rect, ui.make_persistent_id(id), Sense::click_and_drag());
    ui.painter()
        .rect_filled(rect.shrink2(Vec2::new(0.5, 0.0)), 6.0, palette.surface);
    ui.painter().rect_stroke(
        rect.shrink2(Vec2::new(0.5, 0.0)),
        6.0,
        Stroke::new(
            if active { 1.2 } else { 1.0 },
            if active {
                palette.accent_dark
            } else {
                palette.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    let response = response.on_hover_text("Drag horizontally to adjust");
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("{:.0}", *value * display_scale),
        egui::FontId::monospace((width * 0.21).clamp(7.0, 10.5)),
        if active { palette.accent } else { palette.text },
    );
    let (label_rect, _) = ui.allocate_exact_size(Vec2::new(width, 13.0), Sense::hover());
    ui.painter().text(
        label_rect.center(),
        Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(8.5),
        palette.text_muted,
    );
    if response.dragged() {
        let delta = ui.ctx().input(|input| input.pointer.delta().x);
        let min = *range.start();
        let max = *range.end();
        *value = (*value + delta * 2.0 / display_scale.max(1.0)).clamp(min, max);
    }
    (*value - old).abs() > f32::EPSILON
}

fn draw_two_column_shell<const N: usize>(
    ui: &mut egui::Ui,
    height: f32,
    rail_buttons: &[(BorderRailIcon, &str, bool); N],
    mut draw_main: impl FnMut(&mut egui::Ui),
) -> [bool; N] {
    let width = ui.available_width();
    let rail_width = INSPECTOR_ACTION_RAIL_WIDTH.min(width * 0.28);
    let gap = INSPECTOR_RAIL_GAP.min(width * 0.06);
    let main_width = (width - rail_width - gap).max(1.0);
    let (shell_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let mut activated = [false; N];
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(shell_rect)
            .layout(egui::Layout::left_to_right(Align::Min)),
        |shell| {
            shell.spacing_mut().item_spacing = Vec2::ZERO;
            let rail_rect = shell
                .allocate_exact_size(Vec2::new(rail_width, height), Sense::hover())
                .0;
            paint_bs_rail_background(shell.painter(), rail_rect);
            for (index, (icon, tooltip, active)) in rail_buttons.iter().copied().enumerate() {
                let rect = Rect::from_min_size(
                    Pos2::new(
                        rail_rect.left() + (rail_width - 28.0).max(0.0) * 0.5,
                        rail_rect.top() + 8.0 + index as f32 * 38.0,
                    ),
                    Vec2::splat(28.0),
                );
                activated[index] = paint_bs_rail_button(shell, rect, icon, active)
                    .on_hover_text(tooltip)
                    .clicked();
            }
            shell.add_space(gap);
            shell.allocate_ui_with_layout(
                Vec2::new(main_width, height),
                egui::Layout::top_down(Align::Min),
                |main| {
                    egui::Frame::new()
                        .fill(theme::palette().card)
                        .stroke(Stroke::new(1.0, theme::palette().border))
                        .corner_radius(10.0)
                        .inner_margin(10.0)
                        .show(main, |main| {
                            main.set_width((main_width - 22.).max(1.));
                            main.spacing_mut().item_spacing = Vec2::new(5., 8.);
                            draw_main(main);
                        });
                },
            );
        },
    );
    activated
}

fn edit_shape(ui: &mut egui::Ui, state: &mut EditorState) {
    let fps = state.fps();
    if state.selected().is_none() {
        ui.label("Select a layer in the timeline first.");
        return;
    }
    let before = state.edit_snapshot(ui);
    let playhead_sec = state.playhead_sec;
    let project_width = state.project.width.max(1) as f32;
    let project_height = state.project.height.max(1) as f32;
    let mut curve_open = state.shape_curve_open;
    let mut changed = false;
    let Some(layer) = state.selected_mut() else {
        return;
    };
    if layer.kind == LayerKind::Text {
        crate::text_tool::wide(ui, state);
        return;
    }
    let shape_names: Vec<_> = crate::shapes::PAGES
        .iter()
        .flat_map(|page| page.iter().copied())
        .chain(["Polygon", "Bar"])
        .collect();
    let has_keyframe = layer.transform_keyframes.iter().any(|frame| {
        frame.channel == crate::animation::Channel::All
            && (frame.time_sec - playhead_sec).abs() < 0.5 / fps
    });
    let rail_buttons = [
        (BorderRailIcon::Back, "Back to Layer Actions", false),
        (
            BorderRailIcon::Keyframe,
            "Add / Remove Shape Keyframe",
            has_keyframe,
        ),
        (BorderRailIcon::Curve, "Shape Curve / Easing", curve_open),
    ];
    let height = inspector_panel_height(
        220.0,
        !layer.transform_keyframes.is_empty(),
        curve_open,
        false,
    );
    let activated = draw_two_column_shell(ui, height, &rail_buttons, |main| {
        if draw_keyframe_strip(main, &mut layer.transform_keyframes, |frame| {
            (frame.channel == crate::animation::Channel::All).then_some(frame.time_sec)
        }) {
            changed = true;
        }
        if curve_open {
            changed |= draw_easing_panel(main, "Shape Curve", &mut layer.transform_easing);
        }
        main.horizontal(|main| {
            main.label(
                egui::RichText::new(&layer.shape)
                    .size(11.0)
                    .strong()
                    .color(theme::palette().text),
            );
            let lock = widgets::surface_button(
                main,
                if layer.aspect_lock { "Lock" } else { "Free" },
                layer.aspect_lock,
            );
            if lock.on_hover_text("Toggle aspect ratio lock").clicked() {
                layer.aspect_lock = !layer.aspect_lock;
                changed = true;
            }
        });
        main.horizontal(|main| {
            if main.button("‹").on_hover_text("Previous shape").clicked() {
                let index = shape_names
                    .iter()
                    .position(|shape| *shape == layer.shape)
                    .unwrap_or(0);
                layer.shape =
                    shape_names[(index + shape_names.len() - 1) % shape_names.len()].to_owned();
                changed = true;
            }
            let icon = match layer.shape.as_str() {
                "Circle" => Icon::Circle,
                "Triangle" => Icon::Triangle,
                "Rounded Rect" => Icon::Rounded,
                "Diamond" => Icon::Diamond,
                "Star" => Icon::Star,
                "Hexagon" => Icon::Hexagon,
                _ => Icon::Square,
            };
            let (rect, _) = main.allocate_exact_size(
                Vec2::new((main.available_width() - 30.0).max(22.0), 38.0),
                Sense::hover(),
            );
            let size = Vec2::splat(27.);
            if let Some(mut points) = crate::shapes::contour(&layer.shape, size) {
                for pt in &mut points {
                    *pt += rect.center().to_vec2();
                }
                crate::shapes::paint(main.painter(), &points, theme::palette().accent);
            } else {
                widgets::paint_icon(
                    main.painter(),
                    icon,
                    Rect::from_center_size(rect.center(), Vec2::splat(27.0)),
                    theme::palette().accent,
                );
            }
            if main.button("›").on_hover_text("Next shape").clicked() {
                let index = shape_names
                    .iter()
                    .position(|shape| *shape == layer.shape)
                    .unwrap_or(0);
                layer.shape = shape_names[(index + 1) % shape_names.len()].to_owned();
                changed = true;
            }
        });

        let old_x = layer.scale[0].max(0.001);
        let old_y = layer.scale[1];
        if layer.aspect_lock {
            if widgets::tick_slider(main, "Size", &mut layer.scale[0], 0.01..=2.0, 2) {
                layer.scale[1] = (layer.scale[0] * old_y / old_x).clamp(0.01, 2.0);
                changed = true;
            }
        } else {
            changed |= widgets::tick_slider(main, "Width", &mut layer.scale[0], 0.01..=2.0, 2);
            changed |= widgets::tick_slider(main, "Height", &mut layer.scale[1], 0.01..=2.0, 2);
        }
        main.horizontal(|main| {
            let palette = theme::palette();
            main.label(
                egui::RichText::new(format!("X: {:.0}px", layer.scale[0] * project_width))
                    .size(10.0)
                    .color(palette.text_muted),
            );
            main.with_layout(egui::Layout::right_to_left(Align::Center), |main| {
                main.label(
                    egui::RichText::new(format!("Y: {:.0}px", layer.scale[1] * project_height))
                        .size(10.0)
                        .color(palette.text_muted),
                );
            });
        });
    });
    let go_back = activated.first().copied().unwrap_or(false);
    if activated.get(1).copied().unwrap_or(false) {
        toggle_transform_keyframe(layer, playhead_sec, Default::default(), fps);
        changed = true;
    }
    if activated.get(2).copied().unwrap_or(false) {
        curve_open = !curve_open;
    }
    state.shape_curve_open = curve_open;
    if go_back {
        state.tab = InspectorTab::LayerActions;
    }
    if changed {
        state.record_edit(ui, before);
        state.dirty = true;
    }
}

fn speed(ui: &mut egui::Ui, state: &mut EditorState) {
    if state.selected().is_none() {
        ui.label("Select a layer in the timeline first.");
        return;
    }
    let before = state.edit_snapshot(ui);
    let playhead_sec = state.playhead_sec;
    let mut curve_open = state.speed_curve_open;
    let mut changed = false;
    let mut trim_action = None;
    let Some(layer) = state.selected_mut() else {
        return;
    };
    let has_keyframe = layer
        .speed_keyframes
        .iter()
        .any(|frame| (frame.time_sec - playhead_sec).abs() < 0.015);
    let rail_buttons = [
        (BorderRailIcon::Back, "Back to Layer Actions", false),
        (
            BorderRailIcon::Keyframe,
            "Add / Remove Speed Keyframe",
            has_keyframe,
        ),
        (BorderRailIcon::Curve, "Speed Curve / Easing", curve_open),
    ];
    let height =
        inspector_panel_height(220.0, !layer.speed_keyframes.is_empty(), curve_open, false);
    let activated = draw_two_column_shell(ui, height, &rail_buttons, |main| {
        changed |= draw_keyframe_strip(main, &mut layer.speed_keyframes, |frame| {
            Some(frame.time_sec)
        });
        if curve_open {
            changed |= draw_easing_panel(main, "Speed Curve", &mut layer.speed_easing);
        }
        main.horizontal(|main| {
            main.spacing_mut().item_spacing.x = 2.0;
            for (action, (icon, tip)) in [
                (Icon::TrimLeft, "Trim Left"),
                (Icon::Split, "Split"),
                (Icon::TrimRight, "Trim Right"),
                (Icon::Undo, "Reset 1.00x"),
            ]
            .into_iter()
            .enumerate()
            {
                if widgets::icon_button(main, icon, false, tip).clicked() {
                    if action == 3 {
                        if (layer.speed - 1.0).abs() > f32::EPSILON {
                            layer.speed = 1.0;
                            changed = true;
                        }
                    } else {
                        trim_action = Some(action);
                    }
                }
            }
        });
        main.label(
            egui::RichText::new(format!("{:.2}x", layer.speed))
                .font(theme::font_bold(20.))
                .color(theme::palette().accent),
        );
        if widgets::tick_slider(main, "Speed", &mut layer.speed, 0.25..=4.0, 2) {
            layer.speed = (layer.speed * 20.0).round() / 20.0;
            changed = true;
        }
        widgets::scale_labels(main, ["0.25x", "1.00x", "4.00x"]);
    });
    let go_back = activated.first().copied().unwrap_or(false);
    if activated.get(1).copied().unwrap_or(false) {
        toggle_scalar_keyframe(&mut layer.speed_keyframes, playhead_sec, layer.speed);
        changed = true;
    }
    if activated.get(2).copied().unwrap_or(false) {
        curve_open = !curve_open;
    }
    state.speed_curve_open = curve_open;
    if go_back {
        state.tab = InspectorTab::LayerActions;
    }
    if let Some(action) = trim_action {
        match action {
            0 => state.trim_selected_to_playhead(true),
            1 => state.split_at_playhead(),
            _ => state.trim_selected_to_playhead(false),
        }
    }
    if changed {
        state.record_edit(ui, before);
        state.dirty = true;
    }
}

fn audio(ui: &mut egui::Ui, state: &mut EditorState) {
    if state.selected().is_none() {
        ui.label("Select a layer in the timeline first.");
        return;
    }
    let before = state.edit_snapshot(ui);
    let playhead_sec = state.playhead_sec;
    let mut curve_open = state.audio_curve_open;
    let mut changed = false;
    let Some(layer) = state.selected_mut() else {
        return;
    };
    let has_keyframe = layer
        .volume_keyframes
        .iter()
        .any(|frame| (frame.time_sec - playhead_sec).abs() < 0.015);
    let rail_buttons = [
        (BorderRailIcon::Back, "Back to Layer Actions", false),
        (
            BorderRailIcon::Keyframe,
            "Add / Remove Volume Keyframe",
            has_keyframe,
        ),
        (BorderRailIcon::Curve, "Volume Curve / Easing", curve_open),
    ];
    let height =
        inspector_panel_height(210.0, !layer.volume_keyframes.is_empty(), curve_open, false);
    let activated = draw_two_column_shell(ui, height, &rail_buttons, |main| {
        changed |= draw_keyframe_strip(main, &mut layer.volume_keyframes, |frame| {
            Some(frame.time_sec)
        });
        if curve_open {
            changed |= draw_easing_panel(main, "Volume Curve", &mut layer.volume_easing);
        }
        main.horizontal(|main| {
            main.label(
                egui::RichText::new("Audio Volume")
                    .size(11.0)
                    .strong()
                    .color(theme::palette().text),
            );
            main.with_layout(egui::Layout::right_to_left(Align::Center), |main| {
                changed |= widgets::toggle(main, "Mute", &mut layer.muted_audio).clicked();
            });
        });
        if widgets::tick_slider(main, "Volume", &mut layer.volume, 0.0..=200.0, 0) {
            if layer.volume > 0.0 {
                layer.muted_audio = false;
            }
            changed = true;
        }
        widgets::scale_labels(main, ["0%", "100%", "200%"]);
    });
    let go_back = activated.first().copied().unwrap_or(false);
    if activated.get(1).copied().unwrap_or(false) {
        toggle_scalar_keyframe(&mut layer.volume_keyframes, playhead_sec, layer.volume);
        changed = true;
    }
    if activated.get(2).copied().unwrap_or(false) {
        curve_open = !curve_open;
    }
    // A zero-volume key can be the start of a fade. Only the Mute control
    // should silence every key on this layer.
    state.audio_curve_open = curve_open;
    if go_back {
        state.tab = InspectorTab::LayerActions;
    }
    if changed {
        state.record_edit(ui, before);
        state.dirty = true;
    }
}

const STYLES: [(&str, Color32, bool, bool); 3] = [
    ("Mint Glow", Color32::from_rgb(0, 200, 150), true, true),
    ("Clean Outline", Color32::WHITE, true, false),
    ("Soft Shadow", Color32::from_rgb(140, 180, 255), false, true),
];

fn presets(ui: &mut egui::Ui, state: &mut EditorState) {
    if state.selected().is_none() {
        ui.label("Select a layer in the timeline first.");
        return;
    }
    for (name, color, stroke, shadow) in STYLES {
        if ui.button(name).clicked() {
            state.record_history();
            if let Some(layer) = state.selected_mut() {
                layer.color = [color.r(), color.g(), color.b(), color.a()];
                layer.fill_mode = FillMode::Solid;
                layer.stroke_enabled = stroke;
                layer.shadow_enabled = shadow;
            }
            state.dirty = true;
        }
    }
    ui.add_space(8.0);
    widgets::section_title(ui, "Saved Layer Presets");
    if state.layer_presets.is_empty() {
        ui.label(
            egui::RichText::new("Use Layer Options → Save Preset to save a reusable style.")
                .size(10.5)
                .color(theme::palette().text_muted),
        );
    } else {
        let names = state
            .layer_presets
            .iter()
            .map(|preset| preset.name.clone())
            .collect::<Vec<_>>();
        for (index, name) in names.into_iter().enumerate() {
            if ui.button(name).clicked() {
                state.apply_layer_preset(index);
            }
        }
    }
}

fn color_from_bytes(color: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3])
}

fn color_to_bytes(color: Color32) -> [u8; 4] {
    color.to_srgba_unmultiplied()
}

fn camera(ui: &mut egui::Ui, state: &mut EditorState) {
    let before = state.edit_snapshot(ui);
    let values = |s: &EditorState| {
        (
            s.fov,
            s.camera_distance,
            s.focus_blur,
            s.focus_distance,
            s.depth_of_field,
            s.blur_strength,
            s.fog,
            s.fog_settings,
        )
    };
    let old = values(state);
    let palette = theme::palette();
    widgets::section_title(ui, "Camera View");
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 112.0),
        Sense::click_and_drag(),
    );
    ui.painter().rect_filled(rect, 4.0, palette.canvas);
    let origin = Pos2::new(rect.left() + 36.0, rect.center().y);
    let end_x =
        origin.x + (rect.width() - 60.0) * (0.45 + 0.55 * (state.camera_distance - 300.0) / 1400.0);
    let spread = 12.0 + state.fov / 110.0 * 40.0;
    ui.painter().line_segment(
        [origin, Pos2::new(end_x, rect.center().y - spread)],
        Stroke::new(1.35, palette.text),
    );
    ui.painter().line_segment(
        [origin, Pos2::new(end_x, rect.center().y + spread)],
        Stroke::new(1.35, palette.text),
    );
    ui.painter().line_segment(
        [
            Pos2::new(end_x, rect.top() + 8.0),
            Pos2::new(end_x, rect.bottom() - 8.0),
        ],
        Stroke::new(1.0, palette.border),
    );
    widgets::paint_icon(
        ui.painter(),
        Icon::Camera,
        Rect::from_min_size(
            Pos2::new(rect.left() + 8.0, rect.center().y - 10.0),
            Vec2::new(26.0, 20.0),
        ),
        palette.text,
    );
    ui.painter().text(
        Pos2::new(rect.center().x, rect.top() + 22.0),
        Align2::CENTER_CENTER,
        format!("{:.1}°", state.fov),
        egui::FontId::monospace(10.5),
        palette.accent,
    );
    ui.painter().text(
        Pos2::new(rect.center().x, rect.bottom() - 15.0),
        Align2::CENTER_CENTER,
        format!("{:.0}", state.camera_distance),
        egui::FontId::monospace(10.5),
        palette.accent,
    );
    if response.dragged() || response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let t = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            if ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer).y < rect.center().y {
                state.fov = 25.0 + t * 85.0;
            } else {
                state.camera_distance = 300.0 + t * 1400.0;
            }
        }
    }
    ui.add_space(4.0);
    widgets::tick_slider(
        ui,
        "Camera Distance",
        &mut state.camera_distance,
        300.0..=1700.0,
        0,
    );
    ui.add_space(8.0);
    ui.separator();
    widgets::toggle(ui, "Focus Blur", &mut state.focus_blur);
    ui.add_enabled_ui(state.focus_blur, |ui| {
        widgets::tick_slider(
            ui,
            "Focus Distance",
            &mut state.focus_distance,
            0.0..=2000.0,
            0,
        );
        widgets::tick_slider(
            ui,
            "Depth of Field",
            &mut state.depth_of_field,
            0.0..=200.0,
            0,
        );
        widgets::tick_slider(ui, "Blur Strength", &mut state.blur_strength, 0.0..=10.0, 2);
    });
    widgets::toggle(ui, "Fog", &mut state.fog);
    ui.add_enabled_ui(state.fog, |ui| {
        let fog = &mut state.fog_settings;
        ui.horizontal(|ui| {
            ui.label("Color");
            ui.color_edit_button_srgb(&mut fog.color);
            ui.weak(format!(
                "{}  {}  {}",
                fog.color[0], fog.color[1], fog.color[2]
            ));
        });
        widgets::tick_slider(ui, "Near Distance", &mut fog.near, 0.0..=(fog.far - 1.), 0);
        widgets::tick_slider(
            ui,
            "Far Distance",
            &mut fog.far,
            (fog.near + 1.)..=10000.,
            0,
        );
    });
    if old != values(state) {
        state.record_edit(ui, before);
    }
}

fn empty_effects(ui: &mut egui::Ui, state: &mut EditorState) {
    let p = theme::palette();
    let mut search = None;
    ui.spacing_mut().item_spacing = Vec2::splat(6.);
    ui.horizontal_top(|ui| {
        let (back, _) = ui.allocate_exact_size(Vec2::splat(38.), Sense::hover());
        ui.painter().rect_filled(back, 10., p.effect_surface);
        if effect_rail_button(ui, back, Icon::ArrowLeft, "Back to Layer Actions").clicked() {
            state.tab = InspectorTab::LayerActions;
        }
        let w = ui.available_width();
        ui.vertical(|ui| {
            ui.set_width(w);
            egui::Frame::new()
                .fill(p.effect_surface)
                .corner_radius(12.)
                .inner_margin(10.)
                .show(ui, |ui| {
                    ui.set_width((w - 20.).max(1.));
                    ui.horizontal(|ui| {
                        let (icon, _) = ui.allocate_exact_size(Vec2::splat(30.), Sense::hover());
                        ui.painter()
                            .circle_filled(icon.center(), 15., p.accent_soft);
                        widgets::paint_icon(ui.painter(), Icon::Effects, icon.shrink(6.), p.accent);
                        ui.label(
                            egui::RichText::new("No effects yet")
                                .size(14.)
                                .strong()
                                .color(p.text),
                        );
                    });
                    if ui
                        .add_sized(
                            [ui.available_width(), 39.],
                            egui::Button::new(
                                egui::RichText::new("+  Add Effect").strong().color(p.ink),
                            )
                            .fill(p.mint)
                            .stroke(Stroke::NONE)
                            .corner_radius(8.),
                        )
                        .clicked()
                    {
                        search = Some("");
                    }
                });
            ui.horizontal(|ui| {
                let width = ((w - 12.) / 3.).max(1.);
                for term in ["Blur", "Glow", "Color"] {
                    let button =
                        egui::Button::new(egui::RichText::new(term).size(12.).color(p.text))
                            .fill(p.effect_surface)
                            .stroke(Stroke::new(1., p.effect_border))
                            .corner_radius(16.);
                    if ui.add_sized([width, 32.], button).clicked() {
                        search = Some(term);
                    }
                }
            });
        });
    });
    if let Some(term) = search {
        open_effect_browser(state, term);
    }
}

fn open_effect_browser(state: &mut EditorState, search: &str) {
    state.effect_detail = None;
    state.effect_guide = false;
    state.effect_favorites_only = false;
    state.effect_search = search.into();
    state.effect_browser_category = None;
    state.tab = InspectorTab::Browser;
}

fn effects(ui: &mut egui::Ui, state: &mut EditorState) {
    let Some(index) = selected_index(state) else {
        ui.label("Select a layer to edit its effects.");
        return;
    };
    if state.active_layers()[index].effects.is_empty() {
        empty_effects(ui, state);
        return;
    }
    let before = state.edit_snapshot(ui);
    let palette = theme::palette();
    let start = state.active_layers()[index].start_sec;
    let mut time = crate::motion_effects::ParameterTime {
        frame: ((state.playhead_sec - start) * state.fps()).round() as i64,
        jump: None,
    };
    let expanded = state.expanded_effect.clone();
    let mut expand_update = None;
    let mut remove = None;
    let mut reorder = None;
    let mut clear_all = false;
    let mut changed = false;
    let mut go_back = false;
    let mut open_browser = false;
    let mut dragged = state.effect_drag;
    let mut target = None;
    ui.horizontal(|row| {
        row.spacing_mut().item_spacing = Vec2::ZERO;
        let (rail_rect, _) = row.allocate_exact_size(Vec2::new(38.0, 100.0), Sense::hover());
        row.painter()
            .rect_filled(rail_rect, 12.0, palette.effect_input);
        row.painter().rect_stroke(
            rail_rect,
            12.0,
            Stroke::new(1.0, palette.effect_border),
            egui::StrokeKind::Inside,
        );
        let back_rect = Rect::from_min_size(
            Pos2::new(rail_rect.center().x - 15.0, rail_rect.top() + 10.0),
            Vec2::splat(30.0),
        );
        if effect_rail_button(row, back_rect, Icon::ArrowLeft, "Back to Layer Actions").clicked() {
            go_back = true;
        }
        let more_rect = Rect::from_min_size(
            Pos2::new(rail_rect.center().x - 15.0, rail_rect.top() + 52.0),
            Vec2::splat(30.0),
        );
        let more_response = effect_rail_button(row, more_rect, Icon::More, "Effect actions");
        egui::Popup::menu(&more_response).show(|menu| {
            if menu.button("Clear all effects").clicked() {
                clear_all = true;
            }
        });

        row.add_space(8.0);
        let main_width = (row.available_width()).max(0.0);
        row.vertical(|main| {
            main.set_width(main_width);
            egui::Frame::new()
                .fill(palette.effect_panel)
                .inner_margin(0.0)
                .show(main, |main| {
                    let effect_count = state.active_layers_mut()[index].effects.len();
                    for effect_index in 0..effect_count {
                        let key = &state.active_layers()[index].effects[effect_index].effect_type;
                        let definition = state.effect_catalog.as_ref().and_then(|c| {
                            c.get(key)
                                .or_else(|| c.definitions.iter().find(|e| e.id == *key))
                        });
                        let name = definition
                            .map_or(key.as_str(), |e| e.name.as_str())
                            .to_owned();
                        let params = definition
                            .filter(|_| {
                                expanded.as_ref()
                                    == Some(&state.active_layers()[index].effects[effect_index].id)
                            })
                            .map(|d| d.params.clone())
                            .unwrap_or_default();
                        let effect = &mut state.active_layers_mut()[index].effects[effect_index];
                        let is_open = expanded.as_deref() == Some(effect.id.as_str());
                        let card_fill = if effect.enabled {
                            palette.effect_card
                        } else {
                            palette.effect_card.gamma_multiply(0.48)
                        };
                        egui::Frame::new()
                            .fill(card_fill)
                            .stroke(Stroke::new(1.0, palette.effect_border))
                            .corner_radius(8.0)
                            .inner_margin(8.0)
                            .show(main, |card| {
                                card.horizontal(|head| {
                                    head.spacing_mut().item_spacing.x = 5.0;
                                    let name_width = (head.available_width() - 54.0).max(24.0);
                                    let (name_rect, name_response) = head.allocate_exact_size(
                                        Vec2::new(name_width, 30.0),
                                        Sense::click(),
                                    );
                                    if name_response.hovered() {
                                        head.painter().rect_filled(
                                            name_rect,
                                            5.0,
                                            palette.effect_surface,
                                        );
                                    }
                                    head.painter().text(
                                        Pos2::new(name_rect.left() + 2.0, name_rect.center().y),
                                        Align2::LEFT_CENTER,
                                        if is_open { "▾" } else { "▸" },
                                        egui::FontId::proportional(11.0),
                                        if is_open {
                                            palette.accent
                                        } else {
                                            palette.effect_text_muted
                                        },
                                    );
                                    head.painter_at(name_rect).text(
                                        Pos2::new(name_rect.left() + 17.0, name_rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &name,
                                        theme::font_semibold(12.0),
                                        if effect.enabled {
                                            palette.text
                                        } else {
                                            palette.text.gamma_multiply(0.48)
                                        },
                                    );
                                    if name_response.clicked() {
                                        expand_update = Some(if is_open {
                                            None
                                        } else {
                                            Some(effect.id.clone())
                                        });
                                    }
                                    if effect_eye_button(head, effect.enabled, &effect.id).clicked()
                                    {
                                        effect.enabled = !effect.enabled;
                                        changed = true;
                                    }
                                    let (handle, grip) = head
                                        .allocate_exact_size(Vec2::new(19.0, 28.0), Sense::drag());
                                    widgets::paint_icon(
                                        head.painter(),
                                        Icon::Grip,
                                        Rect::from_center_size(handle.center(), Vec2::splat(16.0)),
                                        palette.text_muted,
                                    );
                                    if grip
                                        .on_hover_cursor(egui::CursorIcon::Grab)
                                        .on_hover_text("Drag to reorder")
                                        .drag_started()
                                    {
                                        dragged = Some(effect_index);
                                    }
                                    let header = name_rect.union(handle);
                                    if dragged.is_some()
                                        && head.input(|i| {
                                            i.pointer
                                                .interact_pos()
                                                .is_some_and(|pt| header.contains(pt))
                                        })
                                    {
                                        target = Some(effect_index);
                                        head.painter().hline(
                                            header.x_range(),
                                            header.bottom(),
                                            Stroke::new(2.0, palette.accent),
                                        );
                                    }
                                });

                                if is_open {
                                    card.add_space(3.0);
                                    card.separator();
                                    card.push_id(&effect.id.clone(), |ui| {
                                        changed |= crate::motion_effects::controls(
                                            ui, effect, &mut time, &params,
                                        );
                                        changed |= effect_strength_slider(ui, &mut effect.strength);
                                    });
                                    card.horizontal_wrapped(|actions| {
                                        actions.spacing_mut().item_spacing.x = 6.0;
                                        if actions
                                            .add_enabled(
                                                effect_index > 0,
                                                egui::Button::new("Move Up")
                                                    .fill(palette.effect_surface),
                                            )
                                            .clicked()
                                        {
                                            reorder = Some((effect_index, effect_index - 1));
                                        }
                                        if actions
                                            .add_enabled(
                                                effect_index + 1 < effect_count,
                                                egui::Button::new("Move Down")
                                                    .fill(palette.effect_surface),
                                            )
                                            .clicked()
                                        {
                                            reorder = Some((effect_index, effect_index + 1));
                                        }
                                        if actions
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("Remove")
                                                        .color(palette.danger),
                                                )
                                                .fill(palette.effect_surface),
                                            )
                                            .clicked()
                                        {
                                            remove = Some(effect_index);
                                        }
                                    });
                                }
                            });
                        main.add_space(7.0);
                    }

                    let add = main.add_sized(
                        [main.available_width(), 40.0],
                        egui::Button::new(
                            egui::RichText::new("+  Add Effect")
                                .color(palette.text)
                                .strong(),
                        )
                        .fill(palette.effect_surface)
                        .stroke(Stroke::new(1.0, palette.effect_border))
                        .corner_radius(8.0),
                    );
                    if add.clicked() {
                        open_browser = true;
                    }
                });
        });
    });

    if !ui.input(|i| i.pointer.primary_down()) {
        if let (Some(from), Some(to)) = (dragged.take(), target) {
            if from != to && from < state.active_layers()[index].effects.len() {
                reorder = Some((from, to));
            }
        }
    }
    if let Some(frame) = time.jump {
        state.playing = false;
        state.seek(start + frame as f32 / state.fps());
    }
    state.effect_drag = dragged;
    if let Some(expanded) = expand_update {
        state.expanded_effect = expanded;
    }
    if clear_all && !state.active_layers()[index].effects.is_empty() {
        state.record_edit(ui, before);
        state.active_layers_mut()[index].effects.clear();
        state.expanded_effect = None;
        state.dirty = true;
    } else if let Some(index_to_remove) = remove {
        state.record_edit(ui, before);
        state.active_layers_mut()[index]
            .effects
            .remove(index_to_remove);
        state.expanded_effect = None;
        state.dirty = true;
    } else if let Some((from, to)) = reorder {
        state.record_edit(ui, before);
        let effects = &mut state.active_layers_mut()[index].effects;
        let moved = effects.remove(from);
        effects.insert(to, moved);
        state.dirty = true;
    } else if changed {
        state.record_edit(ui, before);
        state.dirty = true;
    }
    if go_back {
        state.tab = InspectorTab::LayerActions;
    }
    if open_browser {
        open_effect_browser(state, "");
    }
}

fn effect_rail_button(ui: &mut egui::Ui, rect: Rect, icon: Icon, tooltip: &str) -> egui::Response {
    let palette = theme::palette();
    let response = ui.interact(
        rect,
        ui.make_persistent_id(("effect-rail", tooltip)),
        Sense::click(),
    );
    if response.hovered() {
        ui.painter().rect_filled(rect, 7.0, palette.effect_surface);
    }
    widgets::paint_icon(
        ui.painter(),
        icon,
        rect.shrink(8.0),
        if response.hovered() {
            palette.text
        } else {
            palette.effect_text_muted
        },
    );
    response.on_hover_text(tooltip)
}

fn effect_eye_button(ui: &mut egui::Ui, enabled: bool, effect_id: &str) -> egui::Response {
    let palette = theme::palette();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 28.0), Sense::hover());
    let response = ui.interact(
        rect,
        ui.make_persistent_id(("effect-eye", effect_id)),
        Sense::click(),
    );
    let tint = if enabled {
        palette.effect_text_muted
    } else {
        palette.text_dim
    };
    widgets::paint_icon(
        ui.painter(),
        Icon::Eye,
        rect.shrink(5.0),
        if response.hovered() {
            palette.accent
        } else {
            tint
        },
    );
    if !enabled {
        ui.painter().line_segment(
            [rect.left_center(), rect.right_center()],
            Stroke::new(1.2, palette.text_dim),
        );
    }
    response.on_hover_text(if enabled {
        "Hide effect"
    } else {
        "Show effect"
    })
}

fn effect_strength_slider(ui: &mut egui::Ui, strength: &mut f32) -> bool {
    let palette = theme::palette();
    let old = *strength;
    *strength = strength.clamp(0.0, 1.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Mix")
                .size(10.5)
                .color(palette.effect_text_muted),
        );
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!("{:.0}%", *strength * 100.0))
                    .size(10.5)
                    .color(palette.accent),
            );
        });
    });
    let width = ui.available_width().max(1.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click_and_drag());
    let center_y = rect.center().y;
    let track = Rect::from_min_max(
        Pos2::new(rect.left(), center_y - 1.0),
        Pos2::new(rect.right(), center_y + 1.0),
    );
    ui.painter().rect_filled(track, 1.0, palette.effect_border);
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), center_y),
            Pos2::new(rect.left() + rect.width() * *strength, center_y),
        ],
        Stroke::new(2.0, palette.effect_accent_dark),
    );
    let thumb_x = rect.left() + rect.width() * *strength;
    ui.painter().circle_filled(
        Pos2::new(thumb_x, center_y),
        5.0,
        palette.effect_accent_dark,
    );
    if response.dragged() || response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            *strength = ((pointer.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        }
    }
    (*strength - old).abs() > f32::EPSILON
}

fn browser(ui: &mut egui::Ui, state: &mut EditorState) {
    if state.effect_catalog.is_none() {
        ui.label("The bundled effect catalog is unavailable.");
        return;
    }
    if state.effect_browser_category.is_none() {
        ui.horizontal(|ui| {
            ui.add_sized(
                [ui.available_width() - 42., 32.],
                egui::TextEdit::singleline(&mut state.effect_search).hint_text("Search effects..."),
            );
            if widgets::icon_button(ui, Icon::Star, state.effect_favorites_only, "Favorites")
                .clicked()
            {
                state.effect_favorites_only = !state.effect_favorites_only;
            }
        });
        ui.add_space(10.);
    }
    let query = state.effect_search.trim().to_ascii_lowercase();
    if state.effect_browser_category.is_some() || !query.is_empty() || state.effect_favorites_only {
        let catalog = state.effect_catalog.as_ref().unwrap();
        let reference = crate::effect_menu::ENTRIES;
        let entries: Vec<_> = reference
            .iter()
            .copied()
            .chain(
                catalog
                    .definitions
                    .iter()
                    .filter(|e| !reference.iter().any(|r| r.0 == e.key))
                    .map(|e| (e.key.as_str(), e.name.as_str(), e.category.as_str())),
            )
            .filter(|(key, name, cat)| {
                (!state.effect_favorites_only || effect_browser::favorite(state, key, None))
                    && state
                        .effect_browser_category
                        .as_deref()
                        .is_none_or(|id| id == *cat)
                    && (query.is_empty()
                        || name.to_lowercase().contains(&query)
                        || key.contains(&query))
            })
            .map(|(key, name, cat)| (key.to_owned(), name.to_owned(), cat.to_owned()))
            .collect();
        if state.effect_favorites_only {
            ui.strong("Favorites");
        }
        if !query.is_empty() {
            ui.small(format!("RESULTS ({})", entries.len()));
        }
        draw_effect_grid(ui, state, &entries);
        return;
    }

    widgets::section_title(ui, "FEATURED");
    ui.add_space(6.0);
    draw_featured_effects(ui, state);
    ui.add_space(8.0);
    widgets::section_title(ui, "CATEGORIES");
    ui.add_space(6.0);
    draw_effect_categories(ui, state);
}

fn draw_featured_effects(ui: &mut egui::Ui, state: &mut EditorState) {
    let featured = [
        ("brightnesscontrast", "Brightness / Contrast"),
        ("chromakey", "Chroma Key"),
        ("directionalblur", "Directional Blur"),
    ];
    let width = ((ui.available_width() - 16.) / 3.).clamp(78., 180.);
    let art_height = (width * 0.86).clamp(62., 150.);
    egui::ScrollArea::horizontal()
        .id_salt("effect-featured")
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.horizontal(|row| {
                row.spacing_mut().item_spacing.x = 8.0;
                for (index, (key, name)) in featured.into_iter().enumerate() {
                    let (rect, response) =
                        row.allocate_exact_size(Vec2::new(width, art_height + 32.), Sense::click());
                    let art = Rect::from_min_size(rect.min, Vec2::new(width, art_height));
                    crate::gallery::tile(row, art, key, ["color", "key", "blur"][index], false);
                    row.painter().text(
                        Pos2::new(rect.center().x, art.bottom() + 4.0),
                        Align2::CENTER_TOP,
                        if index == 0 && width < 104. {
                            "Brightness /\nContrast"
                        } else {
                            name
                        },
                        egui::FontId::proportional(9.5),
                        theme::palette().text,
                    );
                    if response.hovered() {
                        row.painter().rect_stroke(
                            art,
                            8.0,
                            Stroke::new(1.0, theme::palette().effect_accent_dark),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if response.clicked() {
                        state.effect_detail = Some(key.to_string());
                    }
                }
            });
        });
}

fn draw_effect_categories(ui: &mut egui::Ui, state: &mut EditorState) {
    let width = ui.available_width();
    let tile_width = ((width - 8.0) * 0.5).max(0.0);
    let tile_height = (ui.ctx().content_rect().height() * 0.077).clamp(46., 66.);
    for (row_index, categories) in exoalight_shared::effects::CATEGORIES.chunks(2).enumerate() {
        ui.horizontal(|row| {
            row.spacing_mut().item_spacing.x = 8.0;
            for (category_id, label) in categories {
                let (rect, response) =
                    row.allocate_exact_size(Vec2::new(tile_width, tile_height), Sense::click());
                crate::gallery::tile(row, rect, category_id, category_id, true);
                row.painter().text(
                    rect.center() + Vec2::new(0.0, 1.0),
                    Align2::CENTER_CENTER,
                    label,
                    theme::font_semibold(11.0),
                    Color32::WHITE,
                );
                if response.hovered() {
                    row.painter().rect_stroke(
                        rect,
                        9.0,
                        Stroke::new(1.0, theme::palette().accent),
                        egui::StrokeKind::Inside,
                    );
                }
                if response.clicked() {
                    state.effect_browser_category = Some((*category_id).to_owned());
                }
            }
        });
        if row_index + 1 < exoalight_shared::effects::CATEGORIES.len().div_ceil(2) {
            ui.add_space(7.0);
        }
    }
}

fn draw_effect_grid(
    ui: &mut egui::Ui,
    state: &mut EditorState,
    entries: &[(String, String, String)],
) {
    if entries.is_empty() {
        ui.label("No effects match this search.");
        return;
    }
    let p = theme::palette();
    let width = ui.available_width();
    let cols = ((width / 126.).floor() as usize).clamp(3, 6);
    let stride = (width - 10.) / cols as f32;
    let size = (stride * 0.726).min(106.);
    ui.add_space(10.);
    for items in entries.chunks(cols) {
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, size + 28.), Sense::hover());
        if !ui.is_rect_visible(row.expand(6.)) {
            continue;
        }
        for (i, (key, name, category)) in items.iter().enumerate() {
            let cell = Rect::from_min_size(
                row.min + Vec2::X * (3. + stride * i as f32),
                Vec2::new(stride, row.height()),
            );
            let art = Rect::from_center_size(
                cell.center_top() + Vec2::Y * (size * 0.5 + 3.),
                Vec2::splat(size),
            );
            let res = ui.interact(
                cell,
                ui.make_persistent_id(("fx-tile", key)),
                Sense::click(),
            );
            crate::gallery::tile(ui, art, key, category, false);
            if res.hovered() {
                ui.painter().rect_stroke(
                    art,
                    5.,
                    Stroke::new(1., p.accent),
                    egui::StrokeKind::Inside,
                );
            }
            let text = ui.painter().layout(
                name.clone(),
                theme::font_regular(if stride < 84. { 9. } else { 10.5 }),
                p.text,
                stride - 12.,
            );
            ui.painter().galley(
                art.center_bottom() + Vec2::new(-text.size().x * 0.5, 1.),
                text,
                p.text,
            );
            if effect_browser::favorite(state, key, None)
                || matches!(key.as_str(), "bumpmap" | "colorwheels" | "box" | "cube")
            {
                let center = art.right_top() + Vec2::new(-3., 5.);
                ui.painter()
                    .circle(center, 9., p.panel, Stroke::new(1., p.accent));
                widgets::paint_icon(
                    ui.painter(),
                    if effect_browser::favorite(state, key, None) {
                        Icon::Star
                    } else {
                        Icon::Spiral
                    },
                    Rect::from_center_size(center, Vec2::splat(13.)),
                    p.accent,
                );
            }
            if res.clicked() {
                state.effect_detail = Some(key.clone());
            }
        }
    }
}

fn effect_category_label(id: &str) -> Option<&'static str> {
    exoalight_shared::effects::CATEGORIES
        .iter()
        .find(|(category_id, _)| *category_id == id)
        .map(|(_, label)| *label)
}

fn add_timed_layer(
    state: &mut EditorState,
    kind: LayerKind,
    name: &str,
    color: Color32,
    fraction: f32,
) {
    let duration = state.duration_sec;
    let start = state.playhead_sec.clamp(0.0, duration * 0.85);
    state.add_layer(kind, name, name, color);
    if let Some(layer) = state.selected_mut() {
        layer.start_sec = start;
        layer.end_sec = (start + duration * fraction).min(duration);
    }
}

fn add_layer(ui: &mut egui::Ui, state: &mut EditorState) {
    let mobile = crate::mobile::stacked(ui.ctx().content_rect().size());
    match state.add_tab {
        AddSubTab::Shape => {
            let width = ui.available_width();
            let h = (width / 5.).min(63.);
            let (area, _) = ui.allocate_exact_size(Vec2::new(width, 11. * h), Sense::hover());
            compact::shapes(ui, state, area, false);
        }
        AddSubTab::Object => {
            let columns = 3;
            let card_width = (ui.available_width() - 8. * (columns - 1) as f32) / columns as f32;
            egui::Grid::new("native-objects")
                .num_columns(columns)
                .min_col_width(0.)
                .spacing(Vec2::new(8.0, 8.0))
                .show(ui, |ui| {
                    for (index, (name, kind, icon)) in [
                        ("Camera", LayerKind::Camera, Icon::Camera),
                        ("Null", LayerKind::Null, Icon::Null),
                        ("Empty Group", LayerKind::Group, Icon::Group),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let response = {
                            let (rect, response) =
                                ui.allocate_exact_size(Vec2::new(card_width, 76.), Sense::click());
                            let palette = theme::palette();
                            ui.painter().rect_filled(
                                rect,
                                8.,
                                if response.hovered() {
                                    palette.surface_hover
                                } else {
                                    palette.surface
                                },
                            );
                            widgets::paint_icon(
                                ui.painter(),
                                icon,
                                Rect::from_center_size(
                                    rect.center() - Vec2::new(0., 10.),
                                    Vec2::splat(24.),
                                ),
                                palette.text,
                            );
                            ui.painter().text(
                                rect.center() + Vec2::new(0., 18.),
                                Align2::CENTER_CENTER,
                                name,
                                theme::font_medium((card_width / 7.).clamp(9., 12.)),
                                palette.text,
                            );
                            response
                        };
                        if !mobile && kind == LayerKind::Camera {
                            widgets::badge(
                                ui.painter(),
                                response.rect.right_top() + Vec2::new(-10.0, 5.0),
                                "TRY",
                            );
                        }
                        if response.clicked() {
                            if kind == LayerKind::Group {
                                state.create_empty_group();
                            } else if kind == LayerKind::Null {
                                state.add_layer(kind, name, name, kind.timeline_color());
                                state.tab = InspectorTab::Transform;
                            } else {
                                add_timed_layer(state, kind, name, kind.timeline_color(), 0.5);
                                state.tab = InspectorTab::Camera;
                            }
                        }
                        if (index + 1) % columns == 0 {
                            ui.end_row();
                        }
                    }
                });
        }
        AddSubTab::Template => {
            for (name, color, stroke, shadow) in STYLES {
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.), Sense::click());
                let p = theme::palette();
                ui.painter().rect_filled(
                    rect,
                    4.,
                    if resp.hovered() {
                        p.surface_hover
                    } else {
                        p.input_bg
                    },
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    name,
                    theme::font_bold(14.),
                    color,
                );
                if resp.clicked() {
                    state.add_layer(LayerKind::Text, "Text", "Text", color);
                    let l = state.selected_mut().unwrap();
                    l.stroke_enabled = stroke;
                    l.shadow_enabled = shadow;
                    state.tab = InspectorTab::EditShape;
                }
            }
        }
        AddSubTab::Media | AddSubTab::Audio => crate::media::tray(ui, state),
    }
}
pub(crate) fn insert_tool(s: &mut EditorState, icon: Icon) {
    match icon {
        Icon::Drawing => open_drawing(s),
        Icon::Polygon => crate::vector::start(s),
        Icon::Text => {
            s.add_layer(LayerKind::Text, "Text", "Text", Color32::from_gray(127));
            let height = s.project.height.max(1) as f32;
            let layer = s.selected_mut().unwrap();
            layer.text.clear();
            layer.scale = [0.27, 18. / (height * 0.27)];
            layer.text_style.alignment = crate::text_tool::Alignment::Left;
            s.tab = InspectorTab::EditShape;
        }
        _ => unreachable!(),
    }
}

pub fn open_drawing(state: &mut EditorState) {
    if !state
        .selected()
        .is_some_and(|l| l.kind == LayerKind::Drawing)
    {
        state.add_layer(LayerKind::Drawing, "Drawing", "Drawing", state.brush_color);
    }
    state.multi_select_mode = false;
    state.tab = InspectorTab::Drawing;
    state.inspector_open = true;
}

fn drawing(ui: &mut egui::Ui, state: &mut EditorState) {
    let palette = theme::palette();
    if state
        .selected()
        .is_none_or(|layer| layer.kind != LayerKind::Drawing)
        && ui.button("+ Create Drawing Layer").clicked()
    {
        state.add_layer(LayerKind::Drawing, "Drawing", "Drawing", state.brush_color);
    }
    ui.add_space(4.0);
    widgets::tick_slider(ui, "Brush Size", &mut state.brush_size, 1.0..=28.0, 0);
    ui.add_space(6.);
    let width = ui.available_width();
    let (bar, _) = ui.allocate_exact_size(Vec2::new(width, 28.), Sense::hover());
    let brush = state.brush_color;
    ui.painter().rect_filled(bar, 6., brush);
    let [r, g, b, a] = brush.to_srgba_unmultiplied();
    let foreground = if u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 > 145000 {
        palette.ink
    } else {
        Color32::WHITE
    };
    ui.painter().text(
        bar.left_center() + Vec2::new(10., 0.),
        Align2::LEFT_CENTER,
        format!("#{r:02X}{g:02X}{b:02X} ({}%)", u16::from(a) * 100 / 255),
        theme::font_mono_semibold(11.),
        foreground,
    );
    let clear_rect =
        Rect::from_center_size(bar.right_center() - Vec2::new(31., 0.), Vec2::new(46., 20.));
    let clear = ui.interact(
        clear_rect,
        ui.make_persistent_id("clear-strokes"),
        Sense::click(),
    );
    ui.painter().rect_filled(
        clear_rect,
        4.,
        Color32::from_black_alpha(if clear.hovered() { 175 } else { 114 }),
    );
    ui.painter().text(
        clear_rect.center(),
        Align2::CENTER_CENTER,
        "Clear",
        theme::font_semibold(10.),
        Color32::WHITE,
    );
    let size = (width - 12. - 24.) / 7.;
    let (grid, _) = ui.allocate_exact_size(Vec2::new(width, size * 2. + 16.), Sense::hover());
    ui.painter().rect_filled(grid, 6., palette.viewport);
    widgets::swatches(ui, grid.min + Vec2::splat(6.), size, &mut state.brush_color);
    ui.add_space(8.);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        for (tool, icon, name) in [
            (DrawTool::Pencil, Icon::Pencil, "Pencil"),
            (DrawTool::Brush, Icon::Brush, "Brush"),
            (DrawTool::Smudge, Icon::Smudge, "Smudge"),
            (DrawTool::Eraser, Icon::Eraser, "Eraser"),
        ] {
            let active = state.draw_tool == tool;
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new((width - 18.) / 4., 36.), Sense::click());
            ui.painter().rect_filled(
                rect,
                7.0,
                if active {
                    palette.accent_soft
                } else if response.hovered() {
                    palette.surface_hover
                } else {
                    palette.surface
                },
            );
            widgets::paint_icon(
                ui.painter(),
                icon,
                Rect::from_center_size(rect.center(), Vec2::splat(20.)),
                if active { palette.accent } else { palette.text },
            );
            if response.on_hover_text(name).clicked() {
                state.draw_tool = tool;
            }
        }
    });
    if clear.on_hover_text("Clear Drawing").clicked()
        && state
            .selected()
            .is_some_and(|layer| !layer.strokes.is_empty())
    {
        state.record_history();
        if let Some(layer) = state.selected_mut() {
            layer.strokes.clear();
        }
        state.dirty = true;
    }
    ui.label(
        egui::RichText::new("Draw on the composition canvas")
            .size(10.5)
            .color(palette.text_muted),
    );
}

pub(crate) fn transform_reset_menu(ui: &mut egui::Ui, state: &mut EditorState) {
    let reset = ui.button("Reset");
    egui::Popup::menu(&reset).show(|ui| {
        for (label, tab) in [
            ("Reset Position", Some(TransformSubTab::Position)),
            ("Reset Rotation", Some(TransformSubTab::Rotation)),
            ("Reset Scale", Some(TransformSubTab::Scale)),
            ("Reset Skew", Some(TransformSubTab::Skew)),
            ("Reset All Transform", None),
        ] {
            if ui.button(label).clicked() {
                state.record_history();
                let aspect = state.project.width.max(1) as f32 / state.project.height.max(1) as f32;
                let time = state.playhead_sec;
                let tolerance = 0.5 / state.fps();
                let layer = state.selected_mut().unwrap();
                let old = layer.pose();
                if let Some(tab) = tab {
                    reset_transform_tab(layer, tab);
                } else {
                    reset_all_transform(layer);
                }
                layer.update_pose_keys(time, tolerance);
                layer.transform_contents(old, aspect);
                state.dirty = true;
                ui.close();
            }
        }
    });
}

fn transform(ui: &mut egui::Ui, state: &mut EditorState) {
    if selected_index(state).is_none() {
        ui.label("Select a layer to edit its transform.");
        return;
    }
    if !crate::mobile::stacked(ui.ctx().content_rect().size())
        && !state.transform_curve_open
        && !state.editing_keys()
        && ui.clip_rect().height() > 510.
    {
        let p = theme::palette();
        let layer = state.selected().unwrap();
        let w = state.project.width as f32;
        let h = state.project.height as f32;
        let [x, y] = layer.position;
        let [sx, sy] = layer.scale;
        for (label, value, tab) in [
            (
                "Position",
                format!("X {:.1}   Y {:.1}   Z {:.1}", x * w, y * h, layer.z),
                TransformSubTab::Position,
            ),
            (
                "Size",
                format!("W {:.0}   H {:.0}", sx * w, sy * h),
                TransformSubTab::Scale,
            ),
            (
                "Angle",
                format!("{:.1}°", layer.rotation),
                TransformSubTab::Rotation,
            ),
            (
                "Skew",
                format!("X {:.1}°   Y {:.1}°", layer.skew_x, layer.skew_y),
                TransformSubTab::Skew,
            ),
            (
                "Scale",
                format!("W {:.1}%   H {:.1}%", sx * 100., sy * 100.),
                TransformSubTab::Scale,
            ),
        ] {
            let (r, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 19.), Sense::click());
            let color = if response.hovered() {
                p.mint
            } else {
                p.text_muted
            };
            ui.painter().text(
                r.left_center(),
                Align2::LEFT_CENTER,
                label,
                theme::font_medium(11.),
                color,
            );
            ui.painter().text(
                r.right_center(),
                Align2::RIGHT_CENTER,
                value,
                theme::font_medium(11.),
                color,
            );
            if response.clicked() {
                state.transform_subtab = tab;
                state.transform_channel = crate::animation::Channel::All;
            }
        }
        ui.add_space((ui.clip_rect().bottom() - ui.cursor().top() - 332.).max(0.));
    }
    crate::animation::track_picker(ui, state);
    if state.transform_curve_open {
        crate::animation::graph(ui, state);
        return;
    }
    if state.editing_keys() {
        crate::key_editor::panel(ui, state);
        return;
    }
    let channel = state.transform_channel;
    let fps = state.fps();
    let before = state.edit_snapshot(ui);
    let playhead_sec = state.playhead_sec;
    let project_width = state.project.width.max(1) as f32;
    let project_height = state.project.height.max(1) as f32;
    let mut tab = state.transform_subtab;
    let mut curve_open = state.transform_curve_open;
    let mut more_open = false;
    let mut changed = false;
    let mut go_back = false;
    let Some(layer) = state.selected_mut() else {
        return;
    };
    let old_pose = layer.pose();
    let has_keyframe = layer
        .transform_keyframes
        .iter()
        .any(|frame| frame.channel == channel && (frame.time_sec - playhead_sec).abs() < 0.5 / fps);
    let mobile = crate::mobile::stacked(ui.ctx().content_rect().size());
    let height = if mobile {
        (ui.clip_rect().bottom() - ui.cursor().top()).clamp(156., 280.)
    } else {
        270.
    };
    let width = ui.available_width();
    let density = (width / 228.0).clamp(0.65, 1.0);
    let left_width = 40.0 * density;
    let right_width = 44.0 * density;
    let gap = if mobile { 5.0 } else { 8.0 } * density;
    let main_width = (width - left_width - right_width - gap * 2.0).max(1.0);
    let left_height = if mobile {
        height.min(240.)
    } else {
        160.0 * density
    };
    let right_height = if mobile {
        height.min(240.)
    } else {
        174.0 * density
    };
    let (shell_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    ui.scope_builder(egui::UiBuilder::new().max_rect(shell_rect), |shell| {
        shell.spacing_mut().item_spacing = Vec2::ZERO;
        shell.with_layout(egui::Layout::left_to_right(Align::Min), |row| {
            row.spacing_mut().item_spacing = Vec2::ZERO;
            let left_rect = row
                .allocate_exact_size(Vec2::new(left_width, left_height), Sense::hover())
                .0;
            paint_bs_rail_background(row.painter(), left_rect);
            for (index, (icon, tooltip, active)) in [
                (BorderRailIcon::Back, "Back to Layer Actions", false),
                (
                    BorderRailIcon::Keyframe,
                    "Add / Remove Transform Keyframe",
                    has_keyframe,
                ),
                (BorderRailIcon::Curve, "Curve / Easing", curve_open),
                (BorderRailIcon::More, "Edit Keyframes / Reset", more_open),
            ]
            .into_iter()
            .enumerate()
            {
                let button_size = 28.0 * density;
                let rect = Rect::from_min_size(
                    Pos2::new(
                        left_rect.left() + (left_width - button_size) * 0.5,
                        left_rect.top() + (index as f32 + 0.5) * left_height / 4.
                            - button_size * 0.5,
                    ),
                    Vec2::splat(button_size),
                );
                if paint_bs_rail_button(row, rect, icon, active)
                    .on_hover_text(tooltip)
                    .clicked()
                {
                    match icon {
                        BorderRailIcon::Back => go_back = true,
                        BorderRailIcon::Keyframe => {
                            toggle_transform_keyframe(layer, playhead_sec, channel, fps);
                            changed = true;
                        }
                        BorderRailIcon::Curve => curve_open = !curve_open,
                        BorderRailIcon::More => more_open = !more_open,
                    }
                }
            }

            row.add_space(gap);
            row.allocate_ui_with_layout(
                Vec2::new(main_width, height),
                egui::Layout::top_down(Align::Min),
                |main| {
                    egui::Frame::new()
                        .fill(theme::palette().card)
                        .stroke(Stroke::new(1.0, theme::palette().border))
                        .corner_radius(10.0)
                        .inner_margin(if mobile { 6.0 } else { 10.0 })
                        .show(main, |main| {
                            main.spacing_mut().item_spacing.y = 0.;
                            if layer.kind == LayerKind::Text {
                                changed |= main.text_edit_singleline(&mut layer.text).changed();
                            }
                            match tab {
                                TransformSubTab::Position => {
                                    let chip_width = (main.available_width() - 12.0).max(0.0) / 3.0;
                                    main.horizontal(|row| {
                                        row.spacing_mut().item_spacing.x = 6.0;
                                        row.allocate_ui_with_layout(
                                            Vec2::new(chip_width, 43.0),
                                            egui::Layout::top_down(Align::Center),
                                            |chip| {
                                                changed |= draw_transform_value_chip(
                                                    chip,
                                                    "transform-position-x",
                                                    "X",
                                                    &mut layer.position[0],
                                                    project_width,
                                                    0.0..=1.0,
                                                    true,
                                                );
                                            },
                                        );
                                        row.allocate_ui_with_layout(
                                            Vec2::new(chip_width, 43.0),
                                            egui::Layout::top_down(Align::Center),
                                            |chip| {
                                                changed |= draw_transform_value_chip(
                                                    chip,
                                                    "transform-position-y",
                                                    "Y",
                                                    &mut layer.position[1],
                                                    project_height,
                                                    0.0..=1.0,
                                                    true,
                                                );
                                            },
                                        );
                                        row.allocate_ui_with_layout(
                                            Vec2::new(chip_width, 43.0),
                                            egui::Layout::top_down(Align::Center),
                                            |chip| {
                                                changed |= draw_transform_value_chip(
                                                    chip,
                                                    "transform-position-z",
                                                    "Z",
                                                    &mut layer.z,
                                                    1.0,
                                                    -5000.0..=5000.0,
                                                    false,
                                                );
                                            },
                                        );
                                    });
                                    main.add_space(if mobile { 4. } else { 10. });
                                    let reserved_height = if layer.kind == LayerKind::Text {
                                        36.0
                                    } else {
                                        0.0
                                    };
                                    let pad_height = if mobile {
                                        (main.available_height() - 1.).clamp(52., 222.)
                                    } else {
                                        (main.available_height() - reserved_height)
                                            .clamp(160.0, 180.0)
                                    };
                                    let (pad, _) = main.allocate_exact_size(
                                        Vec2::new(main.available_width(), pad_height),
                                        Sense::hover(),
                                    );
                                    main.painter()
                                        .rect_filled(pad, 8.0, theme::palette().input_bg);
                                    main.painter().rect_stroke(
                                        pad,
                                        8.0,
                                        Stroke::new(1.0, theme::palette().border),
                                        egui::StrokeKind::Inside,
                                    );
                                    let drag_id =
                                        main.make_persistent_id(("transform-touchpad", &layer.id));
                                    let response =
                                        main.interact(pad, drag_id, Sense::click_and_drag());
                                    if response.drag_started() {
                                        if let Some(pointer) = main
                                            .input(|i| i.pointer.press_origin())
                                            .or(response.interact_pointer_pos())
                                        {
                                            main.ctx().data_mut(|data| {
                                                data.insert_temp(drag_id, (pointer, layer.position))
                                            });
                                        }
                                    }
                                    if response.dragged() || response.drag_stopped() {
                                        if let Some(pointer) = response.interact_pointer_pos() {
                                            if let Some((origin, position)) =
                                                main.ctx().data(|data| {
                                                    data.get_temp::<(Pos2, [f32; 2])>(drag_id)
                                                })
                                            {
                                                // Match the displayed composition on both
                                                // axes and keep small gestures precise.
                                                let scale = if mobile {
                                                    main.data(|d| {
                                                        d.get_temp::<Vec2>(egui::Id::unique(
                                                            "transform-stage-size",
                                                        ))
                                                    })
                                                    .unwrap_or(pad.size())
                                                    .max(Vec2::splat(1.))
                                                        / 0.75
                                                } else {
                                                    pad.size()
                                                };
                                                let delta = (pointer - origin) / scale;
                                                let next = [
                                                    (position[0] + delta.x).clamp(-1., 2.),
                                                    (position[1] + delta.y).clamp(-1., 2.),
                                                ];
                                                changed |= layer.position != next;
                                                layer.position = next;
                                            }
                                        }
                                    }
                                    let bracket_color = theme::palette().text_muted;
                                    for (x, y, dx, dy) in [
                                        (pad.left() + 12.0, pad.top() + 12.0, 1.0, 1.0),
                                        (pad.right() - 12.0, pad.top() + 12.0, -1.0, 1.0),
                                        (pad.left() + 12.0, pad.bottom() - 12.0, 1.0, -1.0),
                                        (pad.right() - 12.0, pad.bottom() - 12.0, -1.0, -1.0),
                                    ] {
                                        main.painter().line_segment(
                                            [Pos2::new(x, y), Pos2::new(x + dx * 12.0, y)],
                                            Stroke::new(1.5, bracket_color),
                                        );
                                        main.painter().line_segment(
                                            [Pos2::new(x, y), Pos2::new(x, y + dy * 12.0)],
                                            Stroke::new(1.5, bracket_color),
                                        );
                                    }
                                    main.painter().text(
                                        pad.center(),
                                        Align2::CENTER_CENTER,
                                        "Swipe here to move layer",
                                        egui::FontId::proportional(
                                            (pad.width() / 13.).clamp(8., 11.),
                                        ),
                                        theme::palette().text_muted,
                                    );
                                }
                                TransformSubTab::Rotation => {
                                    let dial_height =
                                        (main.available_height() - 42.0).clamp(110.0, 188.0);
                                    let (dial_area, _) = main.allocate_exact_size(
                                        Vec2::new(main.available_width(), dial_height),
                                        Sense::hover(),
                                    );
                                    let dial_size = (dial_area.width().min(dial_area.height())
                                        - 8.0)
                                        .clamp(100.0, 170.0);
                                    let dial_rect = Rect::from_center_size(
                                        dial_area.center(),
                                        Vec2::splat(dial_size),
                                    );
                                    main.painter().circle_stroke(
                                        dial_rect.center(),
                                        dial_size * 0.46,
                                        Stroke::new(2.0, theme::palette().border),
                                    );
                                    for index in 0..24 {
                                        let angle = index as f32 * std::f32::consts::TAU / 24.0;
                                        let inner = dial_rect.center()
                                            + Vec2::new(angle.cos(), angle.sin())
                                                * dial_size
                                                * 0.39;
                                        let outer = dial_rect.center()
                                            + Vec2::new(angle.cos(), angle.sin())
                                                * dial_size
                                                * 0.44;
                                        main.painter().line_segment(
                                            [inner, outer],
                                            Stroke::new(1.0, theme::palette().text_dim),
                                        );
                                    }
                                    let angle = layer.rotation.to_radians();
                                    let handle = dial_rect.center()
                                        + Vec2::new(angle.cos(), angle.sin()) * dial_size * 0.44;
                                    main.painter().line_segment(
                                        [dial_rect.center().lerp(handle, 0.58), handle],
                                        Stroke::new(2.0, theme::palette().accent),
                                    );
                                    main.painter().circle_filled(
                                        handle,
                                        7.0,
                                        theme::palette().accent,
                                    );
                                    let response = main.interact(
                                        dial_rect,
                                        main.make_persistent_id("transform-rotation-dial"),
                                        Sense::click_and_drag(),
                                    );
                                    if response.dragged() || response.clicked() {
                                        if let Some(pointer) = response.interact_pointer_pos() {
                                            let delta = pointer - dial_rect.center();
                                            let mut angle = delta.y.atan2(delta.x).to_degrees();
                                            if main.input(|i| i.modifiers.shift) {
                                                angle = (angle / 15.).round() * 15.;
                                            }
                                            layer.rotation = angle;
                                            changed = true;
                                        }
                                    }
                                    main.painter().text(
                                        dial_rect.center(),
                                        Align2::CENTER_CENTER,
                                        format!("{:.1}°", layer.rotation),
                                        egui::FontId::monospace(17.0),
                                        theme::palette().accent,
                                    );
                                }
                                TransformSubTab::Scale => {
                                    let old_x = layer.scale[0].max(0.001);
                                    let old_y = layer.scale[1].max(0.001);
                                    let mut x_changed = false;
                                    let mut y_changed = false;
                                    main.columns(3, |columns| {
                                        x_changed = draw_transform_value_chip(
                                            &mut columns[0],
                                            "transform-scale-x",
                                            "Width",
                                            &mut layer.scale[0],
                                            project_width,
                                            0.01..=2.0,
                                            layer.aspect_lock,
                                        );
                                        if inline_icon_button(
                                            &mut columns[1],
                                            "transform-aspect-lock",
                                            Icon::AspectLock,
                                            layer.aspect_lock,
                                            "Toggle aspect ratio lock",
                                        )
                                        .clicked()
                                        {
                                            layer.aspect_lock = !layer.aspect_lock;
                                            changed = true;
                                        }
                                        y_changed = draw_transform_value_chip(
                                            &mut columns[2],
                                            "transform-scale-y",
                                            "Height",
                                            &mut layer.scale[1],
                                            project_height,
                                            0.01..=2.0,
                                            layer.aspect_lock,
                                        );
                                    });
                                    if layer.aspect_lock && x_changed {
                                        layer.scale[1] =
                                            (layer.scale[0] * old_y / old_x).clamp(0.01, 2.0);
                                    } else if layer.aspect_lock && y_changed {
                                        layer.scale[0] =
                                            (layer.scale[1] * old_x / old_y).clamp(0.01, 2.0);
                                    }
                                    changed |= x_changed || y_changed;
                                    if widgets::tick_slider(
                                        main,
                                        "Scale X",
                                        &mut layer.scale[0],
                                        0.01..=2.0,
                                        2,
                                    ) {
                                        if layer.aspect_lock {
                                            layer.scale[1] =
                                                (layer.scale[0] * old_y / old_x).clamp(0.01, 2.0);
                                        }
                                        changed = true;
                                    }
                                    if !layer.aspect_lock
                                        && widgets::tick_slider(
                                            main,
                                            "Scale Y",
                                            &mut layer.scale[1],
                                            0.01..=2.0,
                                            2,
                                        )
                                    {
                                        changed = true;
                                    }
                                }
                                TransformSubTab::Skew => {
                                    main.columns(2, |columns| {
                                        changed |= draw_transform_value_chip(
                                            &mut columns[0],
                                            "transform-skew-x",
                                            "X SKEW",
                                            &mut layer.skew_x,
                                            1.0,
                                            -75.0..=75.0,
                                            true,
                                        );
                                        changed |= draw_transform_value_chip(
                                            &mut columns[1],
                                            "transform-skew-y",
                                            "Y SKEW",
                                            &mut layer.skew_y,
                                            1.0,
                                            -75.0..=75.0,
                                            false,
                                        );
                                    });
                                    changed |= widgets::tick_slider(
                                        main,
                                        "Skew X",
                                        &mut layer.skew_x,
                                        -75.0..=75.0,
                                        1,
                                    );
                                    changed |= widgets::tick_slider(
                                        main,
                                        "Skew Y",
                                        &mut layer.skew_y,
                                        -75.0..=75.0,
                                        1,
                                    );
                                }
                            }
                        });
                },
            );
            row.add_space(gap);
            let right_rect = row
                .allocate_exact_size(Vec2::new(right_width, right_height), Sense::hover())
                .0;
            paint_bs_rail_background(row.painter(), right_rect);
            for (index, (new_tab, icon, tooltip)) in [
                (TransformSubTab::Position, Icon::Position, "Position / Move"),
                (TransformSubTab::Rotation, Icon::Rotation, "Rotation"),
                (TransformSubTab::Scale, Icon::Scale, "Scale"),
                (TransformSubTab::Skew, Icon::Skew, "Skew"),
            ]
            .into_iter()
            .enumerate()
            {
                let button_size = 34.0 * density;
                let rect = Rect::from_min_size(
                    Pos2::new(
                        right_rect.left() + (right_width - button_size) * 0.5,
                        right_rect.top() + (index as f32 + 0.5) * right_height / 4.
                            - button_size * 0.5,
                    ),
                    Vec2::new(button_size, 34.0 * density),
                );
                if paint_panel_subtab(
                    row,
                    rect,
                    ("transform-subtab", index),
                    icon,
                    tab == new_tab,
                    tooltip,
                )
                .clicked()
                {
                    tab = new_tab;
                }
            }
        });
    });

    if layer.pose() != old_pose {
        layer.update_pose_keys(playhead_sec, 0.5 / fps);
    }
    layer.transform_contents(old_pose, project_width / project_height);
    use crate::animation::Channel;
    if tab != state.transform_subtab && channel != Channel::All {
        state.transform_channel = match tab {
            TransformSubTab::Position => Channel::X,
            TransformSubTab::Rotation => Channel::Rotation,
            TransformSubTab::Scale => Channel::Scale,
            TransformSubTab::Skew => Channel::Skew,
        };
    }
    state.transform_subtab = tab;
    state.transform_curve_open = curve_open;
    if more_open {
        state.key_selection = Some(Default::default());
        state.playing = false;
    }
    if go_back {
        state.tab = InspectorTab::LayerActions;
    }
    if changed {
        state.record_edit(ui, before);
        state.dirty = true;
    }
}

pub(crate) fn add_catalog_effect(state: &mut EditorState, key: &str) -> bool {
    let Some(definition) = state
        .effect_catalog
        .as_ref()
        .and_then(|catalog| catalog.get(key))
        .cloned()
    else {
        state.status = Some(format!("Effect {key} is missing from the catalog"));
        return false;
    };
    let Some(index) = selected_index(state) else {
        state.status = Some("Select a layer before adding an effect".into());
        return false;
    };
    if state.active_layers()[index]
        .effects
        .iter()
        .any(|effect| effect.effect_type == definition.id || effect.effect_type == definition.key)
    {
        state.status = Some(format!("{} is already in this layer", definition.name));
        return false;
    }
    state.record_history();
    let mut parameters = definition
        .params
        .into_iter()
        .map(|parameter| (parameter.id, parameter.default))
        .collect::<BTreeMap<_, _>>();
    if key == "pyramid" {
        parameters.insert("lighting".into(), 1.into());
        parameters.insert("texMode".into(), 1.into());
        for (id, v) in [
            ("rotX", 0.),
            ("rotY", 0.),
            ("ambient", 0.1),
            ("precision", 60.),
            ("squeeze", 0.),
            ("orientX", 0.),
            ("orientY", 0.),
            ("orientZ", 0.),
        ] {
            parameters.insert(id.into(), v.into());
        }
    }
    let id = crate::state::unique_id("effect");
    state.expanded_effect = Some(id.clone());
    if let Some(layer) = state.selected_mut() {
        layer.effects.push(Effect {
            id,
            effect_type: definition.id.clone(),
            enabled: true,
            strength: 1.0,
            parameters,
            keyframes: BTreeMap::new(),
        });
    }
    state.dirty = true;
    state.status = Some(format!("{} added", definition.name));
    true
}

fn selected_index(state: &EditorState) -> Option<usize> {
    state
        .active_layers()
        .iter()
        .position(|layer| Some(layer.id.as_str()) == state.selected_layer.as_deref())
}

#[cfg(test)]
mod tests {
    use super::{
        add_catalog_effect, blending_opacity_track_rect, blending_shell_height,
        border_position_button_width, border_shadow_curve_button_width, border_shadow_main_width,
        border_shadow_shell_height, border_shadow_style_button_width, BlendMode, BorderShadowTab,
        BLEND_CATEGORIES, BORDER_SHADOW_CURVE_GAP, BORDER_SHADOW_LEFT_RAIL_WIDTH,
        BORDER_SHADOW_RAIL_GAP, BORDER_SHADOW_RIGHT_RAIL_WIDTH, BORDER_SHADOW_STYLE_GAP,
        BORDER_SHADOW_STYLE_SEPARATOR,
    };
    use crate::state::{EditorState, LayerKind};
    use eframe::egui::{Color32, Pos2, Rect};
    use exoalight_shared::project::{FrameRate, Project};

    #[test]
    fn reference_catalog_resolves_all_categories_and_entries() {
        let cat = exoalight_shared::effects::EffectCatalog::bundled().unwrap();
        assert_eq!(crate::effect_menu::ENTRIES.len(), 184);
        for &(key, name, category) in crate::effect_menu::ENTRIES {
            assert!(cat.get(key).is_some(), "Missing {key} for {name}");
            assert!(super::effect_category_label(category).is_some());
        }
        for &(category, _) in exoalight_shared::effects::CATEGORIES {
            assert!(crate::effect_menu::ENTRIES
                .iter()
                .any(|entry| entry.2 == category));
        }
    }
    #[test]
    fn effect_catalog_addition_is_duplicate_safe() {
        let project = Project::new(
            "effect-test",
            "Effect Test",
            1920,
            1080,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        let mut state = EditorState::new(project, None);
        state.add_layer(LayerKind::Shape, "Shape", "Rectangle", Color32::WHITE);

        assert!(add_catalog_effect(&mut state, "brightnesscontrast"));
        assert!(!add_catalog_effect(&mut state, "brightnesscontrast"));
        let effect = state.selected().unwrap().effects.first().unwrap();
        assert_eq!(effect.effect_type, "absent.brightnesscontrast");
        assert_eq!(effect.strength, 1.0);
        assert_eq!(state.selected().unwrap().effects.len(), 1);
    }

    #[test]
    fn blend_categories_match_html_modes() {
        assert_eq!(
            BLEND_CATEGORIES
                .iter()
                .map(|category| category.name)
                .collect::<Vec<_>>(),
            [
                "Normal",
                "Darken",
                "Lighten",
                "Contrast",
                "Difference",
                "Color",
                "Mask"
            ]
        );
        let all_modes = BLEND_CATEGORIES
            .iter()
            .flat_map(|category| {
                category
                    .modes
                    .iter()
                    .map(move |mode| (category.name, *mode))
            })
            .collect::<Vec<_>>();
        assert_eq!(all_modes.len(), 28);
        for (index, (category, mode)) in all_modes.iter().enumerate() {
            assert_eq!(mode.group(), *category);
            assert!(!all_modes[..index]
                .iter()
                .any(|(_, previous)| previous == mode));
        }
        assert_eq!(all_modes[0].1, BlendMode::Normal);
        assert_eq!(
            all_modes
                .iter()
                .map(|(_, mode)| mode.label())
                .collect::<Vec<_>>(),
            [
                "Normal",
                "Multiply",
                "Darken",
                "Darker Color",
                "Color Burn",
                "Linear Burn",
                "Screen",
                "Lighten",
                "Lighter Color",
                "Color Dodge",
                "Linear Dodge",
                "Overlay",
                "Soft Light",
                "Hard Light",
                "Soft Overlay",
                "Vivid Light",
                "Linear Light",
                "Pin Light",
                "Difference",
                "Exclusion",
                "Subtract",
                "Divide",
                "Hue",
                "Saturation",
                "Color",
                "Luminance",
                "Mask",
                "Exclude",
            ]
        );
    }

    #[test]
    fn blending_shell_reserves_space_for_open_modes_keyframes_and_curve() {
        let base = blending_shell_height("", false, false);
        let open_group = blending_shell_height("Darken", false, false);
        let with_keyframes = blending_shell_height("Darken", true, false);
        let with_curve = blending_shell_height("Darken", true, true);

        assert_eq!(base, 332.0);
        assert!(open_group > base);
        assert!(with_keyframes > open_group);
        assert!(with_curve > with_keyframes);
    }

    #[test]
    fn opacity_slider_thumb_clears_value_badge_at_full_opacity() {
        let slider = Rect::from_min_max(Pos2::new(100.0, 20.0), Pos2::new(240.0, 40.0));
        let value_badge_left = slider.right() + 8.0;
        let track = blending_opacity_track_rect(slider);
        let thumb_radius = 8.0;

        assert!(track.right() + thumb_radius <= value_badge_left);
        assert_eq!(track.left(), slider.left());
    }

    #[test]
    fn border_shadow_shell_grows_for_curve_keyframes_and_trim() {
        let base = border_shadow_shell_height(BorderShadowTab::Border, false, false, false, false);
        assert_eq!(base, 260.0);

        let border_with_curve =
            border_shadow_shell_height(BorderShadowTab::Border, true, false, true, false);
        assert!(border_with_curve > base);

        let with_keyframes =
            border_shadow_shell_height(BorderShadowTab::Border, true, false, true, true);
        assert!(with_keyframes > border_with_curve);

        let stroke_with_trim =
            border_shadow_shell_height(BorderShadowTab::Stroke, false, true, true, false);
        assert!(stroke_with_trim > border_with_curve);
    }

    #[test]
    fn border_shadow_controls_fit_compact_and_wide_inspectors() {
        for inspector_width in [244.0, 310.0] {
            let shell_width = inspector_width - 28.0;
            let main_width = border_shadow_main_width(shell_width);
            let shell_used = BORDER_SHADOW_LEFT_RAIL_WIDTH
                + 2.0 * BORDER_SHADOW_RAIL_GAP
                + main_width
                + BORDER_SHADOW_RIGHT_RAIL_WIDTH;
            assert!((shell_used - shell_width).abs() < 0.01);

            let style_button_width = border_shadow_style_button_width(main_width);
            let style_row_used = 6.0 * style_button_width
                + 6.0 * BORDER_SHADOW_STYLE_GAP
                + BORDER_SHADOW_STYLE_SEPARATOR;
            assert!((style_row_used - main_width).abs() < 0.01);

            let curve_width = main_width - 16.0;
            let curve_button_width = border_shadow_curve_button_width(curve_width);
            let curve_row_used = 4.0 * curve_button_width + 3.0 * BORDER_SHADOW_CURVE_GAP;
            assert!((curve_row_used - curve_width).abs() < 0.01);

            let position_button_width = border_position_button_width(main_width);
            let position_row_used = 3.0 * position_button_width + 2.0 * BORDER_SHADOW_STYLE_GAP;
            assert!((position_row_used - main_width).abs() < 0.01);
        }
    }
}
