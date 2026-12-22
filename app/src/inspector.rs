use crate::state::{
    fill_preview_key, AddSubTab, BlendMode, BorderPosition, BorderShadowEasing,
    BorderShadowKeyframe, BorderShadowTab, DrawTool, EditorState, FillMediaFit, FillMode,
    GradientStop, GradientType, InspectorTab, Layer, LayerKind, OpacityKeyframe, StrokeCap,
    StrokeJoin, StrokeTrimTarget,
};
use crate::theme;
use crate::widgets::{self, Icon};
use eframe::egui::{self, Align, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use exoalign_shared::project::{Clip, Effect, MediaKind, MediaRef, Rational, Track, TrackKind};
use image::{DynamicImage, Rgba, RgbaImage};
use serde_json::Value;
use std::collections::BTreeMap;

pub fn draw(ui: &mut egui::Ui, state: &mut EditorState) {
    #[cfg(target_arch = "wasm32")]
    process_web_media_import(ui, state);
    #[cfg(target_arch = "wasm32")]
    process_web_fill_import(ui, state);
    let palette = theme::palette();
    let panel_rect = ui.available_rect_before_wrap();
    ui.painter_at(panel_rect)
        .rect_filled(panel_rect, 0.0, palette.panel);
    let title = title(state.tab);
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
            | InspectorTab::Blur
            | InspectorTab::Transform
    );
    let header_height = 42.0;
    let (header_rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), header_height),
        Sense::hover(),
    );
    ui.painter().rect_filled(header_rect, 0.0, palette.header);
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
                Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            );
        }
        widgets::paint_icon(
            ui.painter(),
            Icon::ArrowLeft,
            back_rect.shrink(5.0),
            if response.hovered() {
                Color32::WHITE
            } else {
                palette.text_muted
            },
        );
        if response.on_hover_text("Back").clicked() {
            state.tab = match state.tab {
                InspectorTab::Blur => InspectorTab::Browser,
                InspectorTab::Browser => InspectorTab::Effects,
                InspectorTab::ColorFill
                | InspectorTab::BorderShadow
                | InspectorTab::Blending
                | InspectorTab::EditShape
                | InspectorTab::Speed
                | InspectorTab::Audio
                | InspectorTab::Effects
                | InspectorTab::Transform => InspectorTab::LayerActions,
                _ => state.tab,
            };
        }
    }
    ui.painter().line_segment(
        [
            Pos2::new(panel_rect.left(), panel_rect.top() + header_height),
            Pos2::new(panel_rect.right(), panel_rect.top() + header_height),
        ],
        Stroke::new(1.0, palette.border),
    );
    ui.painter().line_segment(
        [panel_rect.left_top(), panel_rect.left_bottom()],
        Stroke::new(1.0, palette.border),
    );
    egui::ScrollArea::vertical()
        .id_salt("inspector-content")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin {
                    left: 14,
                    right: 14,
                    top: 0,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    ui.add_space(12.0);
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
                        InspectorTab::Blur => blur(ui, state),
                        InspectorTab::Add => add_layer(ui, state),
                        InspectorTab::Drawing => drawing(ui, state),
                        InspectorTab::Transform => transform(ui, state),
                    }
                    ui.add_space(18.0);
                });
        });
}

fn title(tab: InspectorTab) -> &'static str {
    match tab {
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
        InspectorTab::Blur => "Blur",
        InspectorTab::Add => "Add Layer",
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
        Stroke::new(1.0, Color32::from_white_alpha(18)),
        egui::StrokeKind::Inside,
    );
    widgets::paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
        Color32::from_rgb(219, 226, 240),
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
        Stroke::new(1.0, Color32::from_white_alpha(18)),
        egui::StrokeKind::Inside,
    );
    widgets::paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + 19.5),
            Vec2::splat(19.0),
        ),
        Color32::from_rgb(219, 226, 240),
    );
    ui.painter().text(
        Pos2::new(rect.center().x, rect.top() + 35.0),
        Align2::CENTER_TOP,
        label,
        egui::FontId::proportional(9.5),
        Color32::from_rgb(219, 226, 240),
    );
    response.on_hover_text(label.replace('\n', " "))
}

fn layer_actions(ui: &mut egui::Ui, state: &mut EditorState) {
    let Some(layer) = state.selected() else {
        ui.label("Select a layer in the timeline to see its editing tools.");
        return;
    };
    ui.label(
        egui::RichText::new(format!("Selected: {}", layer.name))
            .size(12.0)
            .color(theme::palette().text_muted),
    );
    ui.add_space(7.0);

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 6.4;
        ui.columns(5, |columns| {
            for (index, (icon, label)) in [
                (Icon::Speed, "Speed"),
                (Icon::TrimLeft, "Trim Left"),
                (Icon::Split, "Split"),
                (Icon::TrimRight, "Trim Right"),
                (Icon::Audio, "Audio"),
            ]
            .into_iter()
            .enumerate()
            {
                if action_icon_button(&mut columns[index], icon, label).clicked() {
                    match index {
                        0 => state.tab = InspectorTab::Speed,
                        1 => state.trim_selected_to_playhead(true),
                        2 => state.split_at_playhead(),
                        3 => state.trim_selected_to_playhead(false),
                        _ => state.tab = InspectorTab::Audio,
                    }
                    state.inspector_open = true;
                }
            }
        });
    });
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
                (Icon::EditShape, "Edit\nShape", InspectorTab::EditShape),
                (Icon::Star, "Presets", InspectorTab::Presets),
                (Icon::Effects, "Effects", InspectorTab::Effects),
            ]
            .into_iter()
            .enumerate()
            {
                if action_category_button(&mut columns[index], icon, label).clicked() {
                    state.tab = tab;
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
    let pattern_previews = BUILTIN_PATTERNS
        .iter()
        .filter_map(|name| {
            state
                .image_previews
                .get(&pattern_preview_key(name))
                .cloned()
                .map(|preview| ((*name).to_owned(), preview))
        })
        .collect::<Vec<_>>();
    let before = state.snapshot();
    let palette = theme::palette();
    let content_width = ui
        .available_width()
        .min(ui.max_rect().width())
        .clamp(160.0, 310.0);
    let mut status_message = None;
    let mut fill_changed = false;
    let mut open_media_picker = false;
    let mut selected_pattern = None;
    let layer = state.selected_mut().expect("selected layer was checked");
    let original_color = Color32::from_rgba_unmultiplied(
        layer.color[0],
        layer.color[1],
        layer.color[2],
        layer.color[3],
    );
    let original_mode = layer.fill_mode;
    let mut selected_color = original_color;

    let (tabs_rect, _) = ui.allocate_exact_size(Vec2::new(content_width, 46.0), Sense::hover());
    ui.painter()
        .rect_filled(tabs_rect, 8.0, Color32::from_rgb(20, 23, 32));
    ui.painter().rect_stroke(
        tabs_rect,
        8.0,
        Stroke::new(1.0, Color32::from_white_alpha(18)),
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
            ui.painter()
                .rect_filled(rect, 6.0, Color32::from_rgb(45, 52, 72));
            ui.painter().rect_stroke(
                rect,
                6.0,
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 200, 150, 100)),
                egui::StrokeKind::Inside,
            );
        } else if response.hovered() {
            ui.painter().rect_filled(
                rect,
                6.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 15),
            );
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
        ui.painter()
            .rect_filled(none_rect, 10.0, Color32::from_rgb(21, 24, 34));
        let dash = Stroke::new(1.0, Color32::from_rgb(49, 56, 77));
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
                Color32::from_rgb(46, 52, 73)
            } else {
                Color32::from_rgb(35, 40, 55)
            },
        );
        ui.painter().rect_stroke(
            restore_rect,
            6.0,
            Stroke::new(1.0, Color32::from_rgb(40, 46, 62)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            restore_rect.center(),
            Align2::CENTER_CENTER,
            "Restore Solid Color",
            egui::FontId::proportional(11.0),
            Color32::from_rgb(238, 242, 248),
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
            .rect_filled(color_box_rect, 8.0, Color32::from_rgb(18, 21, 30));
        ui.painter().rect_stroke(
            color_box_rect,
            8.0,
            Stroke::new(1.0, Color32::from_white_alpha(18)),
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
        let header_color =
            Color32::from_rgb(selected_color.r(), selected_color.g(), selected_color.b());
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
            format!(
                "#{:02X}{:02X}{:02X} ({}%)",
                selected_color.r(),
                selected_color.g(),
                selected_color.b(),
                alpha_pct
            ),
            egui::FontId::monospace(11.0),
            Color32::from_rgb(17, 24, 39),
        );
        egui::Popup::menu(&header_response).show(|ui| {
            egui::color_picker::color_picker_color32(
                ui,
                &mut selected_color,
                egui::color_picker::Alpha::OnlyBlend,
            );
        });

        let swatches = [
            "#FF4444", "#F5A623", "#FFEE58", "#22D636", "#17E1E1", "#3857FF", "#C744E8", "#FFFFFF",
            "#C4C4C4", "#8A8A8A", "#4A4A4A", "#000000", "#64B5E6", "#8FC992",
        ];
        let swatch_origin = Pos2::new(color_box_rect.left() + 8.0, header_rect.bottom() + 7.0);
        for (index, hex) in swatches.into_iter().enumerate() {
            let swatch = parse_hex_color(hex).unwrap_or(Color32::WHITE);
            let column = index % 7;
            let row = index / 7;
            let rect = Rect::from_min_size(
                Pos2::new(
                    swatch_origin.x + column as f32 * (swatch_size + 4.0),
                    swatch_origin.y + row as f32 * (swatch_size + 4.0),
                ),
                Vec2::splat(swatch_size),
            );
            let response = ui.interact(
                rect,
                ui.make_persistent_id(("layer-color-swatch", index)),
                Sense::click(),
            );
            let selected = swatch.r() == selected_color.r()
                && swatch.g() == selected_color.g()
                && swatch.b() == selected_color.b();
            ui.painter().rect_filled(rect, 5.0, swatch);
            ui.painter().rect_stroke(
                rect,
                5.0,
                Stroke::new(
                    if selected { 2.0 } else { 1.0 },
                    if selected {
                        Color32::WHITE
                    } else {
                        Color32::from_white_alpha(36)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            if response.clicked() {
                selected_color = Color32::from_rgba_unmultiplied(
                    swatch.r(),
                    swatch.g(),
                    swatch.b(),
                    selected_color.a(),
                );
            }
        }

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
                    Color32::from_rgb(49, 56, 77)
                } else {
                    Color32::from_rgb(37, 43, 59)
                },
            );
            ui.painter().rect_stroke(
                button_rect,
                7.0,
                Stroke::new(
                    1.0,
                    if active {
                        Color32::from_rgba_unmultiplied(0, 200, 150, 115)
                    } else {
                        Color32::from_white_alpha(18)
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
                    Color32::from_rgb(203, 210, 224)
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
                    status_message = Some("Click any swatch or pick a custom color".to_owned());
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
                selected_color = Color32::from_rgba_unmultiplied(
                    selected_color.r(),
                    selected_color.g(),
                    selected_color.b(),
                    (opacity * 255.0).round() as u8,
                );
            }
        }
        let track_rect =
            Rect::from_center_size(slider_rect.center(), Vec2::new(slider_rect.width(), 4.0));
        ui.painter()
            .rect_filled(track_rect, 2.0, Color32::from_rgb(46, 53, 72));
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
        ui.painter().circle_stroke(
            thumb_center,
            6.0,
            Stroke::new(2.0, Color32::from_rgb(14, 19, 27)),
        );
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
        layer.color = [
            selected_color.r(),
            selected_color.g(),
            selected_color.b(),
            selected_color.a(),
        ];
    }
    if color_changed || mode_changed || fill_changed {
        state.record_snapshot(before);
        state.dirty = true;
    }
    if let Some(message) = status_message {
        state.status = Some(message);
    }
    if let Some(pattern) = selected_pattern {
        if let Some(preview) = state
            .image_previews
            .get(&pattern_preview_key(&pattern))
            .cloned()
        {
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
                Color32::from_rgb(45, 52, 72)
            } else {
                Color32::from_rgb(37, 43, 59)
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
                    Color32::from_white_alpha(18)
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
                    Color32::WHITE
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
        .fill(Color32::from_rgb(32, 37, 52))
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(18)))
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
    let border = Stroke::new(1.0, color);
    match gradient_type {
        GradientType::Linear => {
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(rect.left_top(), Color32::from_rgb(28, 31, 41));
            mesh.colored_vertex(rect.right_top(), Color32::from_rgb(238, 242, 248));
            mesh.colored_vertex(rect.right_bottom(), Color32::from_rgb(238, 242, 248));
            mesh.colored_vertex(rect.left_bottom(), Color32::from_rgb(28, 31, 41));
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            painter.add(egui::Shape::mesh(mesh));
            painter.rect_stroke(rect, 2.0, border, egui::StrokeKind::Inside);
        }
        GradientType::Radial => {
            painter.rect_filled(rect, 2.0, Color32::from_rgb(238, 242, 248));
            painter.circle_filled(
                rect.center(),
                rect.height() * 0.42,
                Color32::from_rgb(20, 23, 32),
            );
            painter.rect_stroke(rect, 2.0, border, egui::StrokeKind::Inside);
        }
        GradientType::Sweep => {
            painter.rect_filled(rect, 2.0, Color32::from_rgb(47, 54, 74));
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(rect.center().x, rect.center().y),
                    rect.right_top(),
                    rect.right_bottom(),
                ],
                Color32::from_rgb(238, 242, 248),
                Stroke::NONE,
            ));
            painter.rect_stroke(rect, 2.0, border, egui::StrokeKind::Inside);
        }
    }
}

fn paint_gradient_stops(painter: &egui::Painter, rect: Rect, stops: &[GradientStop; 2]) {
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
    pattern_previews: &[(String, (egui::TextureHandle, [u32; 2]))],
    content_width: f32,
    palette: theme::Palette,
) -> (bool, Option<String>, bool) {
    let mut changed = false;
    let mut selected_pattern = None;
    let (picker_rect, picker_response) =
        ui.allocate_exact_size(Vec2::new(content_width, 40.0), Sense::click());
    ui.painter()
        .rect_filled(picker_rect, 8.0, Color32::from_rgb(37, 43, 59));
    ui.painter().rect_stroke(
        picker_rect,
        8.0,
        Stroke::new(1.0, Color32::from_white_alpha(18)),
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
    ui.painter()
        .rect_filled(fit_rect, 8.0, Color32::from_rgb(20, 23, 32));
    ui.painter().rect_stroke(
        fit_rect,
        8.0,
        Stroke::new(1.0, Color32::from_white_alpha(18)),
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
            ui.painter()
                .rect_filled(rect, 6.0, Color32::from_rgb(38, 44, 62));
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
                Color32::from_rgb(180, 189, 209)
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
    for (index, (name, (texture, _))) in pattern_previews.iter().enumerate() {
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
        let source = format!("builtin:{name}");
        let active = layer.fill_media_source.as_deref() == Some(source.as_str());
        ui.painter()
            .rect_filled(rect, 6.0, Color32::from_rgb(30, 36, 51));
        ui.painter().image(
            texture.id(),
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
                    Color32::from_white_alpha(18)
                },
            ),
            egui::StrokeKind::Inside,
        );
        let clicked = response.clicked();
        response.on_hover_text(name);
        if clicked {
            layer.fill_mode = FillMode::Media;
            layer.fill_media_name = Some(name.clone());
            layer.fill_media_source = Some(source);
            selected_pattern = Some(name.clone());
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

const BUILTIN_PATTERNS: [&str; 3] = ["Cyber Grid", "Sunset Wave", "Forest Mist"];

fn pattern_preview_key(name: &str) -> String {
    format!("builtin-pattern:{name}")
}

fn ensure_pattern_previews(ctx: &egui::Context, state: &mut EditorState) {
    for name in BUILTIN_PATTERNS {
        let key = pattern_preview_key(name);
        if state.image_previews.contains_key(&key) {
            continue;
        }
        let Some(image) = builtin_pattern_image(name) else {
            continue;
        };
        let preview = image_to_texture(ctx, key.clone(), image);
        state.image_previews.insert(key, preview);
    }
}

pub(crate) fn load_fill_previews(ctx: &egui::Context, state: &mut EditorState) {
    ensure_pattern_previews(ctx, state);
    let sources = state
        .layers
        .iter()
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
                let preview = image_to_texture(ctx, key.clone(), image);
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

fn decode_fill_source(source: &str) -> Result<DynamicImage, String> {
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
) -> (egui::TextureHandle, [u32; 2]) {
    let dimensions = [image.width(), image.height()];
    let rgba = image.to_rgba8();
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [dimensions[0] as usize, dimensions[1] as usize],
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
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp"])
            .pick_file()
        else {
            return;
        };
        let name = path
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or("Image")
            .to_owned();
        let mime = image_mime_type(&path);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                state.status = Some(format!("Could not read image {}: {error}", path.display()));
                return;
            }
        };
        apply_fill_media_bytes(ui.ctx(), state, name, mime, bytes);
    }

    #[cfg(target_arch = "wasm32")]
    {
        if state.fill_import_pending.replace(true) {
            return;
        }
        let pending = std::rc::Rc::clone(&state.pending_fill_import);
        let ctx = ui.ctx().clone();
        wasm_bindgen_futures::spawn_local(async move {
            let result = async {
                let Some(file) = rfd::AsyncFileDialog::new()
                    .add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file()
                    .await
                else {
                    return Err("Image selection cancelled".to_owned());
                };
                let name = file.file_name();
                let mime = image_mime_type(std::path::Path::new(&name));
                let bytes = file.read().await;
                if bytes.len() > 20 * 1024 * 1024 {
                    return Err("Image exceeds the 20 MiB shared-project limit".to_owned());
                }
                Ok((name, mime, bytes))
            }
            .await;
            *pending.borrow_mut() = Some(result);
            ctx.request_repaint();
        });
    }
}

#[cfg(target_arch = "wasm32")]
fn process_web_fill_import(ui: &egui::Ui, state: &mut EditorState) {
    let result = state.pending_fill_import.borrow_mut().take();
    let Some(result) = result else {
        return;
    };
    state.fill_import_pending.set(false);
    match result {
        Ok((name, mime, bytes)) => apply_fill_media_bytes(ui.ctx(), state, name, mime, bytes),
        Err(error) if error == "Image selection cancelled" => {}
        Err(error) => state.status = Some(error),
    }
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
    let texture = image_to_texture(ctx, format!("fill-media:{layer_id}"), image);
    if let Some(layer) = state.selected_mut() {
        layer.fill_mode = FillMode::Media;
        layer.fill_media_name = Some(name.clone());
        layer.fill_media_source = Some(source);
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
    let before = state.snapshot();
    let playhead_sec = state.playhead_sec;
    let mut open_group = state.blending_open_group.clone();
    let mut curve_open = state.blending_curve_open;
    let mut changed = false;
    let mut go_back = false;
    let mut status_message = None;
    let layer = state.selected_mut().expect("selected layer was checked");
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
        state.record_snapshot(before);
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
        painter.rect_filled(track_rect, 2.0, Color32::from_rgb(46, 53, 72));
        painter.rect_filled(
            Rect::from_min_max(track_rect.min, Pos2::new(knob_x, track_rect.bottom())),
            2.0,
            theme::palette().accent,
        );
        painter.circle_filled(
            Pos2::new(knob_x, track_rect.center().y),
            8.0,
            Color32::from_rgba_unmultiplied(0, 242, 169, 56),
        );
        painter.circle_filled(
            Pos2::new(knob_x, track_rect.center().y),
            6.0,
            theme::palette().accent,
        );
        painter.circle_stroke(
            Pos2::new(knob_x, track_rect.center().y),
            6.0,
            Stroke::new(1.5, Color32::from_rgb(14, 19, 27)),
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
        painter.rect_filled(value_rect, 6.0, Color32::from_rgb(20, 23, 32));
        painter.rect_stroke(
            value_rect,
            6.0,
            Stroke::new(1.0, Color32::from_rgb(52, 59, 77)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            value_rect.center(),
            Align2::CENTER_CENTER,
            format!("{:.0}%", layer.opacity * 100.0),
            egui::FontId::monospace(11.0),
            Color32::from_rgb(237, 241, 250),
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
    let center = rect.center();
    painter.circle_filled(
        center - Vec2::new(3.0, 0.0),
        5.5,
        Color32::from_rgba_unmultiplied(169, 178, 199, 150),
    );
    let dotted_center = center + Vec2::new(3.0, 0.0);
    for index in 0..10 {
        let angle = std::f32::consts::TAU * index as f32 / 10.0;
        let start = dotted_center + Vec2::new(angle.cos(), angle.sin()) * 4.1;
        let end = dotted_center + Vec2::new(angle.cos(), angle.sin()) * 5.8;
        painter.line_segment(
            [start, end],
            Stroke::new(1.4, Color32::from_rgb(169, 178, 199)),
        );
    }
}

fn draw_opacity_keyframe_strip(
    ui: &mut egui::Ui,
    layer: &mut Layer,
    changed: &mut bool,
    status_message: &mut Option<String>,
) {
    egui::Frame::new()
        .fill(Color32::from_rgb(27, 32, 48))
        .stroke(Stroke::new(1.0, Color32::from_rgb(52, 59, 77)))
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
                    .color(Color32::from_rgb(183, 192, 212)),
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
    egui::Frame::new()
        .fill(Color32::from_rgb(27, 32, 48))
        .stroke(Stroke::new(1.0, Color32::from_rgb(52, 59, 77)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(8, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Opacity Curve / Easing")
                        .size(10.5)
                        .strong()
                        .color(Color32::from_rgb(231, 236, 248)),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(border_shadow_easing_label(layer.opacity_easing))
                            .size(9.5)
                            .color(theme::palette().accent),
                    );
                });
            });
            ui.add_space(6.0);
            let (graph_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(graph_rect, 5.0, Color32::from_rgb(20, 24, 36));
            painter.rect_stroke(
                graph_rect,
                5.0,
                Stroke::new(1.0, Color32::from_rgb(50, 58, 76)),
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
                    Stroke::new(1.0, Color32::from_rgb(37, 43, 59)),
                );
                painter.line_segment(
                    [
                        Pos2::new(graph_rect.left(), y),
                        Pos2::new(graph_rect.right(), y),
                    ],
                    Stroke::new(1.0, Color32::from_rgb(37, 43, 59)),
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
            painter.add(egui::Shape::line(
                points,
                Stroke::new(2.0, theme::palette().accent),
            ));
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
                            Color32::from_rgba_unmultiplied(0, 242, 169, 35)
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
                                theme::palette().accent
                            } else {
                                Color32::from_rgb(52, 59, 77)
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
                            theme::palette().accent
                        } else {
                            Color32::from_rgb(185, 194, 214)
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
    for (index, category) in BLEND_CATEGORIES.iter().enumerate() {
        let has_active = category.modes.contains(&layer.blend_mode);
        let is_open = !category.single && open_group.as_deref() == Some(category.name);
        let active_label = if has_active {
            layer.blend_mode.label()
        } else {
            ""
        };
        let group_stroke = if has_active {
            Color32::from_rgba_unmultiplied(0, 242, 169, 102)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 15)
        };
        egui::Frame::new()
            .fill(Color32::from_rgb(32, 37, 53))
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
                        Color32::from_rgba_unmultiplied(255, 255, 255, 10)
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
                    Color32::from_rgb(230, 235, 247),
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
        Color32::from_rgb(0, 242, 169),
    );
    let check_center = Pos2::new(pill_rect.right() - 9.0, pill_rect.center().y);
    painter.circle_filled(check_center, 8.5, Color32::from_rgb(0, 230, 160));
    painter.line_segment(
        [
            check_center + Vec2::new(-3.0, 0.0),
            check_center + Vec2::new(-0.5, 2.5),
        ],
        Stroke::new(1.8, Color32::from_rgb(12, 20, 18)),
    );
    painter.line_segment(
        [
            check_center + Vec2::new(-0.5, 2.5),
            check_center + Vec2::new(4.0, -3.0),
        ],
        Stroke::new(1.8, Color32::from_rgb(12, 20, 18)),
    );
}

fn draw_blend_card(ui: &mut egui::Ui, mode: BlendMode, layer: &mut Layer, changed: &mut bool) {
    let (card_rect, response) = ui.allocate_exact_size(Vec2::new(58.0, 66.0), Sense::click());
    let thumb_rect = Rect::from_min_size(
        Pos2::new(card_rect.left() + 2.0, card_rect.top()),
        Vec2::new(54.0, 46.0),
    );
    let active = layer.blend_mode == mode;
    paint_blend_preview(ui.painter(), thumb_rect, mode, active, response.hovered());
    ui.painter().text(
        Pos2::new(card_rect.center().x, card_rect.top() + 53.0),
        Align2::CENTER_TOP,
        mode.label(),
        egui::FontId::proportional(9.5),
        if active {
            Color32::from_rgb(0, 242, 169)
        } else {
            Color32::from_rgb(155, 165, 188)
        },
    );
    if response.hovered() {
        ui.painter().rect_filled(
            thumb_rect.shrink(2.0),
            8.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 5),
        );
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
) {
    let border = if active {
        theme::palette().accent
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, 72)
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, 9.0, Color32::from_rgb(20, 24, 34));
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
    let left_peak = [
        Pos2::new(inner.left() + 4.0, inner.bottom()),
        Pos2::new(inner.left() + 4.0, inner.top() + 28.0),
        Pos2::new(inner.left() + 10.0, inner.top() + 22.0),
        Pos2::new(inner.left() + 16.0, inner.top() + 28.0),
        Pos2::new(inner.left() + 16.0, inner.bottom()),
    ];
    let right_peak = [
        Pos2::new(inner.right() - 17.0, inner.bottom()),
        Pos2::new(inner.right() - 17.0, inner.top() + 26.0),
        Pos2::new(inner.right() - 11.0, inner.top() + 20.0),
        Pos2::new(inner.right() - 5.0, inner.top() + 26.0),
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
            15.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 230),
        );
    } else if mode == BlendMode::Exclude {
        scene.circle_filled(inner.center(), 15.0, Color32::from_rgb(156, 163, 175));
        for (x, y) in [(-7.0, -7.0), (1.0, -7.0), (-7.0, 1.0), (1.0, 1.0)] {
            scene.rect_filled(
                Rect::from_center_size(inner.center() + Vec2::new(x, y), Vec2::splat(7.0)),
                0.0,
                Color32::from_rgb(209, 213, 219),
            );
        }
    } else {
        let overlay = match mode.group() {
            "Darken" => Color32::from_rgb(164, 58, 219),
            "Lighten" => Color32::from_rgb(238, 72, 196),
            "Contrast" => Color32::from_rgb(122, 59, 235),
            "Difference" => Color32::from_rgb(44, 169, 82),
            "Color" => Color32::from_rgb(196, 49, 184),
            _ => Color32::from_rgb(211, 78, 198),
        };
        for step in (0..5).rev() {
            scene.circle_filled(
                inner.center() + Vec2::new(-2.0, -2.0),
                16.0 - step as f32 * 2.0,
                Color32::from_rgba_unmultiplied(
                    overlay.r(),
                    overlay.g(),
                    overlay.b(),
                    (60 + step * 25) as u8,
                ),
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
    let before = state.snapshot();
    let playhead_sec = state.playhead_sec;
    let mut tab = state.border_shadow_tab;
    let mut curve_open = state.border_shadow_curve_open;
    let mut trim_target = state.stroke_trim_target;
    let mut changed = false;
    let mut status_message = None;
    let mut go_back = false;
    let layer = state.selected_mut().expect("selected layer was checked");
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
                        BorderRailIcon::Back => false,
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
        state.record_snapshot(before);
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
}

fn paint_bs_rail_background(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, 10.0, Color32::from_rgb(20, 23, 32));
    painter.rect_stroke(
        rect,
        10.0,
        Stroke::new(1.0, Color32::from_white_alpha(18)),
        egui::StrokeKind::Inside,
    );
}

fn paint_bs_rail_button(
    ui: &mut egui::Ui,
    rect: Rect,
    icon: BorderRailIcon,
    active: bool,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.make_persistent_id(("border-shadow-rail", icon as u8)),
        Sense::click(),
    );
    let color = if active || response.hovered() {
        Color32::from_rgb(0, 242, 169)
    } else {
        Color32::from_rgb(154, 164, 187)
    };
    if active {
        ui.painter()
            .rect_filled(rect, 7.0, Color32::from_rgba_unmultiplied(0, 242, 169, 36));
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, 7.0, Color32::from_white_alpha(18));
    }
    let center = rect.center();
    match icon {
        BorderRailIcon::Back => {
            ui.painter().line_segment(
                [
                    Pos2::new(center.x + 5.0, center.y),
                    Pos2::new(center.x - 6.0, center.y),
                ],
                Stroke::new(1.8, color),
            );
            ui.painter().line_segment(
                [
                    Pos2::new(center.x - 6.0, center.y),
                    Pos2::new(center.x, center.y - 6.0),
                ],
                Stroke::new(1.8, color),
            );
            ui.painter().line_segment(
                [
                    Pos2::new(center.x - 6.0, center.y),
                    Pos2::new(center.x, center.y + 6.0),
                ],
                Stroke::new(1.8, color),
            );
        }
        BorderRailIcon::Keyframe => {
            let points = [
                Pos2::new(center.x, center.y - 7.0),
                Pos2::new(center.x + 7.0, center.y),
                Pos2::new(center.x, center.y + 7.0),
                Pos2::new(center.x - 7.0, center.y),
            ];
            ui.painter().add(egui::Shape::closed_line(
                points.to_vec(),
                Stroke::new(1.7, color),
            ));
            ui.painter().line_segment(
                [
                    Pos2::new(center.x - 3.0, center.y),
                    Pos2::new(center.x + 3.0, center.y),
                ],
                Stroke::new(1.5, color),
            );
            ui.painter().line_segment(
                [
                    Pos2::new(center.x, center.y - 3.0),
                    Pos2::new(center.x, center.y + 3.0),
                ],
                Stroke::new(1.5, color),
            );
        }
        BorderRailIcon::Curve => {
            let graph = Rect::from_center_size(center, Vec2::new(16.0, 16.0));
            ui.painter().rect_stroke(
                graph,
                2.0,
                Stroke::new(1.5, color),
                egui::StrokeKind::Inside,
            );
            let points = (0..=12).map(|step| {
                let t = step as f32 / 12.0;
                let eased = t * t * (3.0 - 2.0 * t);
                Pos2::new(
                    graph.left() + t * graph.width(),
                    graph.bottom() - eased * graph.height(),
                )
            });
            ui.painter()
                .add(egui::Shape::line(points.collect(), Stroke::new(1.5, color)));
        }
    }
    response
}

fn paint_bs_subtab(
    ui: &mut egui::Ui,
    rect: Rect,
    tab: BorderShadowTab,
    active: bool,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.make_persistent_id(("border-shadow-subtab", tab as u8)),
        Sense::click(),
    );
    if active {
        ui.painter()
            .rect_filled(rect, 8.0, Color32::from_rgb(35, 42, 61));
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, 8.0, Color32::from_white_alpha(15));
    }
    if active {
        ui.painter().rect_stroke(
            rect,
            8.0,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 242, 169, 72)),
            egui::StrokeKind::Inside,
        );
    }
    let color = if active || response.hovered() {
        Color32::from_rgb(0, 242, 169)
    } else {
        Color32::from_rgb(154, 164, 187)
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
    egui::Frame::NONE
        .fill(Color32::from_rgb(27, 32, 48))
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(18)))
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
                    .color(Color32::from_rgb(183, 192, 212)),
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
    egui::Frame::NONE
        .fill(Color32::from_rgb(27, 32, 48))
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(18)))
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
                        .color(Color32::from_rgb(207, 215, 232))
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(border_shadow_easing_label(layer.border_shadow_easing))
                            .size(easing_size)
                            .color(Color32::from_rgb(0, 242, 169)),
                    );
                });
            });
            ui.add_space(5.0);
            let (graph, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
            ui.painter()
                .rect_filled(graph, 6.0, Color32::from_rgb(20, 23, 32));
            ui.painter().rect_stroke(
                graph,
                6.0,
                Stroke::new(1.0, Color32::from_white_alpha(15)),
                egui::StrokeKind::Inside,
            );
            let plot = graph.shrink2(Vec2::new(10.0, 6.0));
            ui.painter().line_segment(
                [Pos2::new(plot.left(), plot.bottom()), plot.right_bottom()],
                Stroke::new(1.0, Color32::from_rgb(44, 51, 71)),
            );
            ui.painter().line_segment(
                [plot.left_bottom(), plot.left_top()],
                Stroke::new(1.0, Color32::from_rgb(44, 51, 71)),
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
                Stroke::new(2.2, Color32::from_rgb(0, 242, 169)),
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
                                Color32::from_rgb(0, 242, 169)
                            } else {
                                Color32::from_white_alpha(18)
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
                            Color32::from_rgb(0, 242, 169)
                        } else {
                            Color32::from_rgb(185, 194, 214)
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
                .color(Color32::from_rgb(237, 241, 250)),
        );
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            *changed |= draw_bs_toggle(ui, "Toggle Stroke", &mut layer.stroke_enabled);
        });
    });
    ui.add_space(10.0);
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
    ui.add_space(10.0);
    draw_bs_style_row(ui, layer, changed);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let button_width = ((ui.available_width() - 8.0) / 2.0).max(40.0);
        for (target, label) in [
            (StrokeTrimTarget::Start, "Start"),
            (StrokeTrimTarget::End, "End"),
        ] {
            let active = *trim_target == target;
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(button_width, 30.0), Sense::click());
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
            .fill(Color32::from_rgb(27, 32, 48))
            .stroke(Stroke::new(1.0, Color32::from_white_alpha(18)))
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
                            .color(Color32::from_rgb(184, 193, 214)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", *value))
                                .monospace()
                                .size(10.0)
                                .color(Color32::from_rgb(0, 242, 169)),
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
    painter.rect_filled(
        rect,
        6.0,
        if active {
            Color32::from_rgba_unmultiplied(0, 242, 169, 36)
        } else {
            Color32::from_rgb(34, 40, 56)
        },
    );
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(
            1.0,
            if active {
                Color32::from_rgb(0, 242, 169)
            } else {
                Color32::from_white_alpha(18)
            },
        ),
        egui::StrokeKind::Inside,
    );
    let color = if active {
        Color32::from_rgb(0, 242, 169)
    } else {
        Color32::from_rgb(207, 215, 232)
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
                .color(Color32::from_rgb(237, 241, 250)),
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
                .color(Color32::from_rgb(237, 241, 250)),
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
                    "{} {} {}",
                    layer.shadow_color[0], layer.shadow_color[1], layer.shadow_color[2]
                ))
                .monospace()
                .size(10.5)
                .color(Color32::from_rgb(180, 189, 209)),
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
    let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 30.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 6.0, Color32::from_rgb(34, 40, 56));
    ui.painter().rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, Color32::from_white_alpha(15)),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        if mint {
            Color32::from_rgb(0, 242, 169)
        } else {
            Color32::from_rgb(230, 235, 247)
        },
    );
}

fn draw_bs_toggle(ui: &mut egui::Ui, id: &str, enabled: &mut bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(42.0, 23.0), Sense::click());
    if response.clicked() {
        *enabled = !*enabled;
    }
    ui.painter().rect_filled(
        rect,
        12.0,
        if *enabled {
            Color32::from_rgb(0, 242, 169)
        } else {
            Color32::from_rgb(47, 54, 73)
        },
    );
    let thumb_x = if *enabled {
        rect.right() - 11.5
    } else {
        rect.left() + 11.5
    };
    ui.painter()
        .circle_filled(Pos2::new(thumb_x, rect.center().y), 9.0, Color32::WHITE);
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
    let mut changed = false;
    ui.horizontal(|ui| {
        if let Some(label) = options.label {
            draw_bs_label_pill(ui, label, false);
        }
        let value_width = 48.0;
        let ruler_width = (ui.available_width() - value_width - 8.0).max(36.0);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ruler_width, 32.0), Sense::click_and_drag());
        ui.painter()
            .rect_filled(rect, 5.0, Color32::from_rgb(20, 23, 32));
        let tick_color = Color32::from_white_alpha(58);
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
            Stroke::new(2.0, Color32::from_rgb(0, 242, 169)),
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
        ui.painter()
            .rect_filled(value_rect, 6.0, Color32::from_rgb(20, 23, 32));
        ui.painter().rect_stroke(
            value_rect,
            6.0,
            Stroke::new(1.0, Color32::from_white_alpha(18)),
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
            Color32::from_rgb(237, 241, 250),
        );
    });
    changed
}

fn paint_bs_button(painter: &egui::Painter, rect: Rect, label: &str, active: bool, danger: bool) {
    painter.rect_filled(
        rect,
        7.0,
        if active {
            Color32::from_rgba_unmultiplied(0, 242, 169, 24)
        } else {
            Color32::from_rgb(34, 40, 56)
        },
    );
    painter.rect_stroke(
        rect,
        7.0,
        Stroke::new(
            1.0,
            if active {
                Color32::from_rgb(0, 242, 169)
            } else {
                Color32::from_white_alpha(18)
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
            Color32::from_rgb(255, 123, 136)
        } else if active {
            Color32::from_rgb(0, 242, 169)
        } else {
            Color32::from_rgb(230, 235, 247)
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
    match easing {
        BorderShadowEasing::Linear => t,
        BorderShadowEasing::EaseIn => t * t,
        BorderShadowEasing::EaseOut => 1.0 - (1.0 - t).powi(2),
        BorderShadowEasing::EaseInOut => {
            if t < 0.5 {
                2.0 * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(2) * 0.5
            }
        }
    }
}

fn edit_shape(ui: &mut egui::Ui, state: &mut EditorState) {
    if state.selected().is_none() {
        ui.label("Select a layer in the timeline first.");
        return;
    }
    let before = state.snapshot();
    let mut changed = false;
    let layer = state.selected_mut().expect("selected layer was checked");
    egui::ComboBox::from_id_salt("shape-type")
        .selected_text(&layer.shape)
        .show_ui(ui, |ui| {
            for shape in [
                "Rectangle",
                "Rounded Rect",
                "Circle",
                "Triangle",
                "Diamond",
                "Star",
                "Hexagon",
            ] {
                changed |= ui
                    .selectable_value(&mut layer.shape, shape.to_owned(), shape)
                    .changed();
            }
        });
    changed |= widgets::tick_slider(ui, "Width", &mut layer.scale[0], 0.01..=1.0, 2);
    changed |= widgets::tick_slider(ui, "Height", &mut layer.scale[1], 0.01..=1.0, 2);
    if changed {
        state.record_snapshot(before);
        state.dirty = true;
    }
}

fn speed(ui: &mut egui::Ui, state: &mut EditorState) {
    if state.selected().is_none() {
        ui.label("Select a layer in the timeline first.");
        return;
    }
    let before = state.snapshot();
    let mut reset = false;
    ui.horizontal(|ui| {
        for (label, action) in [
            ("Trim Left", 0),
            ("Split", 1),
            ("Trim Right", 2),
            ("Reset", 3),
        ] {
            if ui.small_button(label).clicked() {
                match action {
                    0 => state.trim_selected_to_playhead(true),
                    1 => state.split_at_playhead(),
                    2 => state.trim_selected_to_playhead(false),
                    _ => reset = true,
                }
            }
        }
    });
    if reset {
        state.record_snapshot(before.clone());
        if let Some(layer) = state.selected_mut() {
            layer.speed = 1.0;
        }
        state.dirty = true;
    }
    let layer = state.selected_mut().expect("selected layer was checked");
    let changed = widgets::tick_slider(ui, "Speed", &mut layer.speed, 0.25..=4.0, 2);
    if changed {
        state.record_snapshot(before);
        state.dirty = true;
    }
}

fn audio(ui: &mut egui::Ui, state: &mut EditorState) {
    if state.selected().is_none() {
        ui.label("Select a layer in the timeline first.");
        return;
    }
    let before = state.snapshot();
    let mut changed = false;
    let layer = state.selected_mut().expect("selected layer was checked");
    changed |= widgets::toggle(ui, "Mute", &mut layer.muted_audio).clicked();
    changed |= widgets::tick_slider(ui, "Volume", &mut layer.volume, 0.0..=200.0, 0);
    if layer.volume <= 0.0 {
        layer.muted_audio = true;
    }
    if changed {
        state.record_snapshot(before);
        state.dirty = true;
    }
}

fn presets(ui: &mut egui::Ui, state: &mut EditorState) {
    if state.selected().is_none() {
        ui.label("Select a layer in the timeline first.");
        return;
    }
    for (name, color, stroke, shadow) in [
        ("Mint Glow", Color32::from_rgb(0, 200, 150), true, true),
        ("Clean Outline", Color32::WHITE, true, false),
        ("Soft Shadow", Color32::from_rgb(140, 180, 255), false, true),
    ] {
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
}

fn color_from_bytes(color: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3])
}

fn color_to_bytes(color: Color32) -> [u8; 4] {
    [color.r(), color.g(), color.b(), color.a()]
}

fn camera(ui: &mut egui::Ui, state: &mut EditorState) {
    let palette = theme::palette();
    widgets::section_title(ui, "Camera View");
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 112.0),
        Sense::click_and_drag(),
    );
    ui.painter().rect_filled(rect, 4.0, palette.canvas);
    let origin = Pos2::new(rect.left() + 36.0, rect.center().y);
    let end_x = rect.right() - 24.0;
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
            state.fov = 25.0 + ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0) * 85.0;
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
}

fn effects(ui: &mut egui::Ui, state: &mut EditorState) {
    let Some(index) = selected_index(state) else {
        ui.label("Select a layer to edit its effects.");
        return;
    };
    let before = state.snapshot();
    let mut remove = None;
    let mut reorder = None;
    let mut toggled = false;
    let effect_names = state
        .effect_catalog
        .as_ref()
        .map(|catalog| {
            catalog
                .definitions
                .iter()
                .map(|definition| (definition.id.clone(), definition.name.clone()))
                .collect::<BTreeMap<_, _>>()
        })
        .unwrap_or_default();
    let layer = &mut state.layers[index];
    if layer.effects.is_empty() {
        ui.label("No effects on this layer yet.");
    }
    let effect_count = layer.effects.len();
    for (effect_index, effect) in layer.effects.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                effect_names
                    .get(&effect.effect_type)
                    .unwrap_or(&effect.effect_type),
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let mut enabled = effect.enabled;
                if widgets::toggle(ui, "Enabled", &mut enabled).clicked() {
                    effect.enabled = enabled;
                    toggled = true;
                }
                if ui.small_button("x").clicked() {
                    remove = Some(effect_index);
                } else if effect_index > 0 && ui.small_button("Up").clicked() {
                    reorder = Some((effect_index, effect_index - 1));
                } else if effect_index + 1 < effect_count && ui.small_button("Down").clicked() {
                    reorder = Some((effect_index, effect_index + 1));
                }
            });
        });
    }
    if let Some(index) = remove {
        state.record_snapshot(before);
        if let Some(layer) = state.selected_mut() {
            layer.effects.remove(index);
        }
        state.dirty = true;
    } else if let Some((from, to)) = reorder {
        state.record_snapshot(before);
        if let Some(layer) = state.selected_mut() {
            layer.effects.swap(from, to);
        }
        state.dirty = true;
    } else if toggled {
        state.record_snapshot(before);
        state.dirty = true;
    }
    if ui.button("+ Add Effect").clicked() {
        state.tab = InspectorTab::Browser;
    }
}

fn browser(ui: &mut egui::Ui, state: &mut EditorState) {
    ui.add(
        egui::TextEdit::singleline(&mut state.effect_search)
            .hint_text("Search effects")
            .desired_width(ui.available_width()),
    );
    let Some(catalog) = state.effect_catalog.as_ref() else {
        ui.label("The local effect catalog is unavailable. Check the app assets.");
        return;
    };
    let entries = catalog
        .search(&state.effect_search)
        .into_iter()
        .map(|effect| {
            (
                effect.key.clone(),
                effect.name.clone(),
                effect.category.clone(),
            )
        })
        .collect::<Vec<_>>();
    if entries.is_empty() {
        ui.label("No effects match this search.");
    }
    for (category_id, category_label) in exoalign_shared::effects::CATEGORIES {
        let category_entries = entries
            .iter()
            .filter(|(_, _, category)| category == category_id)
            .cloned()
            .collect::<Vec<_>>();
        if category_entries.is_empty() {
            continue;
        }
        let response = ui.collapsing(*category_label, |ui| {
            for (key, name, _) in &category_entries {
                if ui.button(name).clicked() {
                    add_catalog_effect(state, key);
                    state.tab = InspectorTab::Effects;
                }
            }
        });
        if *category_id == "blur" && response.header_response.clicked() {
            state.tab = InspectorTab::Blur;
        }
    }
}

fn blur(ui: &mut egui::Ui, state: &mut EditorState) {
    for effect in [
        "Box Blur",
        "Directional Blur",
        "Gaussian Blur",
        "Inner Blur",
        "Linear Streaks",
        "Mask Blur",
        "Mosaic",
        "Motion Blur",
        "Sharpen",
        "Streak Strips",
        "Unsharp Mask",
        "Warp Blur",
    ] {
        if ui.button(effect).clicked() {
            add_effect(state, effect);
            state.tab = InspectorTab::Effects;
        }
    }
}

fn add_layer(ui: &mut egui::Ui, state: &mut EditorState) {
    ui.horizontal_wrapped(|ui| {
        for (tab, label) in [
            (AddSubTab::Shape, "Shape"),
            (AddSubTab::Object, "Object"),
            (AddSubTab::Text, "Text"),
            (AddSubTab::Media, "Media"),
        ] {
            if widgets::surface_button(ui, label, state.add_tab == tab).clicked() {
                state.add_tab = tab;
            }
        }
    });
    ui.add_space(10.0);
    match state.add_tab {
        AddSubTab::Shape => {
            egui::Grid::new("native-shapes")
                .num_columns(5)
                .spacing(Vec2::new(4.0, 6.0))
                .show(ui, |ui| {
                    for (index, (name, icon)) in [
                        ("Circle", Icon::Circle),
                        ("Square", Icon::Square),
                        ("Cross", Icon::Cross),
                        ("Pie", Icon::Pie),
                        ("Triangle", Icon::Triangle),
                        ("Hexagon", Icon::Hexagon),
                        ("Star", Icon::Star),
                        ("Arrow", Icon::Arrow),
                        ("Rect", Icon::Square),
                        ("Polygon", Icon::Polygon),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if shape_card(ui, name, icon).clicked() {
                            state.add_layer(
                                LayerKind::Shape,
                                name,
                                name,
                                Color32::from_rgb(0, 200, 150),
                            );
                        }
                        if index % 5 == 4 {
                            ui.end_row();
                        }
                    }
                });
        }
        AddSubTab::Object => {
            egui::Grid::new("native-objects")
                .num_columns(2)
                .spacing(Vec2::new(8.0, 8.0))
                .show(ui, |ui| {
                    for (index, (name, kind, icon)) in [
                        ("Camera", LayerKind::Camera, Icon::Camera),
                        ("Null", LayerKind::Null, Icon::Null),
                        ("Group", LayerKind::Group, Icon::Group),
                        ("Drawing", LayerKind::Drawing, Icon::Drawing),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if add_card(ui, name, icon).clicked() {
                            let color = if kind == LayerKind::Drawing {
                                state.brush_color
                            } else {
                                kind.timeline_color()
                            };
                            state.add_layer(kind, name, name, color);
                            if kind == LayerKind::Drawing {
                                state.tab = InspectorTab::Drawing;
                            }
                        }
                        if index % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
        }
        AddSubTab::Text => {
            if add_card(ui, "Text Layer", Icon::Text).clicked() {
                state.add_layer(
                    LayerKind::Text,
                    "Text",
                    "Text",
                    Color32::from_rgb(238, 242, 248),
                );
            }
        }
        AddSubTab::Media => {
            if ui.button("Import image…").clicked() {
                import_media(ui, state);
            }
            ui.label(
                egui::RichText::new("Imported still images render on the composition.")
                    .color(theme::palette().text_muted),
            );
        }
    }
}

fn shape_card(ui: &mut egui::Ui, label: &str, icon: Icon) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
    ui.painter().rect_filled(
        rect,
        5.0,
        if response.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        },
    );
    widgets::paint_icon(ui.painter(), icon, rect.shrink(9.0), palette.text_muted);
    response.on_hover_text(label)
}

fn add_card(ui: &mut egui::Ui, label: &str, icon: Icon) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(72.0, 52.0), Sense::click());
    ui.painter().rect_filled(rect, 7.0, palette.surface);
    widgets::paint_icon(
        ui.painter(),
        icon,
        Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.center().y - 9.0),
            Vec2::splat(18.0),
        ),
        palette.text_muted,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 31.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(11.0),
        palette.text,
    );
    response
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
    ui.label(format!("Brush Size: {:.0}px", state.brush_size));
    widgets::tick_slider(ui, "Brush Size", &mut state.brush_size, 1.0..=28.0, 0);
    ui.horizontal(|ui| {
        let mut color = state.brush_color;
        ui.color_edit_button_srgba(&mut color);
        if color != state.brush_color {
            state.brush_color = color;
        }
        ui.label(format!(
            "#{:02X}{:02X}{:02X}",
            state.brush_color.r(),
            state.brush_color.g(),
            state.brush_color.b()
        ));
    });
    let swatches = [
        "#FF4444", "#F5A623", "#FFEB3B", "#1ED760", "#16E0D6", "#3957FF", "#C744E8", "#FFFFFF",
        "#B8B8B8", "#808080", "#454545", "#000000", "#5DB5D9", "#8CC78A",
    ];
    egui::Grid::new("drawing-swatches")
        .num_columns(7)
        .spacing(Vec2::splat(4.0))
        .show(ui, |ui| {
            for (index, hex) in swatches.iter().enumerate() {
                let color = parse_hex_color(hex).unwrap_or(Color32::WHITE);
                let (rect, response) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                ui.painter().rect_filled(rect, 4.0, color);
                if response.clicked() {
                    state.brush_color = color;
                }
                if index % 7 == 6 {
                    ui.end_row();
                }
            }
        });
    ui.horizontal(|ui| {
        for (tool, icon, name) in [
            (DrawTool::Pencil, Icon::Pencil, "Pencil"),
            (DrawTool::Brush, Icon::Brush, "Brush"),
            (DrawTool::Eraser, Icon::Eraser, "Eraser"),
        ] {
            let active = state.draw_tool == tool;
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::click());
            ui.painter().rect_filled(
                rect,
                7.0,
                if active {
                    theme::palette().accent.gamma_multiply(0.12)
                } else {
                    palette.surface
                },
            );
            widgets::paint_icon(
                ui.painter(),
                icon,
                rect.shrink(12.0),
                if active { palette.accent } else { palette.text },
            );
            if response.on_hover_text(name).clicked() {
                state.draw_tool = tool;
            }
        }
    });
    if ui.button("Clear Drawing").clicked()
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

fn transform(ui: &mut egui::Ui, state: &mut EditorState) {
    if selected_index(state).is_none() {
        ui.label("Select a layer to edit its transform.");
        return;
    }
    let before = state.snapshot();
    let mut changed = false;
    let layer = state.selected_mut().expect("selected layer was checked");
    ui.horizontal(|ui| {
        ui.label("Position X");
        changed |= ui
            .add(
                egui::DragValue::new(&mut layer.position[0])
                    .range(0.0..=1.0)
                    .speed(0.005),
            )
            .changed();
    });
    ui.horizontal(|ui| {
        ui.label("Position Y");
        changed |= ui
            .add(
                egui::DragValue::new(&mut layer.position[1])
                    .range(0.0..=1.0)
                    .speed(0.005),
            )
            .changed();
    });
    ui.horizontal(|ui| {
        ui.label("Scale X");
        changed |= ui
            .add(
                egui::DragValue::new(&mut layer.scale[0])
                    .range(0.01..=2.0)
                    .speed(0.005),
            )
            .changed();
    });
    ui.horizontal(|ui| {
        ui.label("Scale Y");
        changed |= ui
            .add(
                egui::DragValue::new(&mut layer.scale[1])
                    .range(0.01..=2.0)
                    .speed(0.005),
            )
            .changed();
    });
    ui.horizontal(|ui| {
        ui.label("Rotation");
        changed |= ui
            .add(
                egui::DragValue::new(&mut layer.rotation)
                    .range(-360.0..=360.0)
                    .speed(0.5)
                    .suffix("°"),
            )
            .changed();
    });
    ui.horizontal(|ui| {
        ui.label("Opacity");
        changed |= ui
            .add(egui::Slider::new(&mut layer.opacity, 0.0..=1.0).show_value(true))
            .changed();
    });
    if layer.kind == LayerKind::Text {
        ui.label("Text");
        changed |= ui.text_edit_multiline(&mut layer.text).changed();
    }
    if changed {
        state.record_snapshot(before);
        state.dirty = true;
    }
}

fn add_effect(state: &mut EditorState, name: &str) {
    if selected_index(state).is_none() {
        state.status = Some("Select a layer before adding an effect".into());
        return;
    }
    state.record_history();
    if let Some(layer) = state.selected_mut() {
        layer.effects.push(Effect {
            id: crate::state::unique_id("effect"),
            effect_type: name.to_owned(),
            enabled: true,
            parameters: BTreeMap::<String, Value>::new(),
            keyframes: BTreeMap::new(),
        });
    }
    state.dirty = true;
    state.status = Some(format!("{name} added"));
}

fn add_catalog_effect(state: &mut EditorState, key: &str) {
    let Some(definition) = state
        .effect_catalog
        .as_ref()
        .and_then(|catalog| catalog.get(key))
        .cloned()
    else {
        state.status = Some(format!("Effect {key} is missing from the catalog"));
        return;
    };
    if selected_index(state).is_none() {
        state.status = Some("Select a layer before adding an effect".into());
        return;
    }
    state.record_history();
    let parameters = definition
        .params
        .into_iter()
        .map(|parameter| (parameter.id, parameter.default))
        .collect::<BTreeMap<_, _>>();
    if let Some(layer) = state.selected_mut() {
        layer.effects.push(Effect {
            id: crate::state::unique_id("effect"),
            effect_type: definition.id.clone(),
            enabled: true,
            parameters,
            keyframes: BTreeMap::new(),
        });
    }
    state.dirty = true;
    state.status = Some(format!("{} added", definition.name));
}

fn import_media(ui: &egui::Ui, state: &mut EditorState) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp"])
            .pick_file()
        else {
            return;
        };
        let decoded_image = match image::open(&path) {
            Ok(image) => image,
            Err(error) => {
                state.status = Some(format!("Could not read image {}: {error}", path.display()));
                return;
            }
        };
        let name = path
            .file_stem()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or("Media")
            .to_owned();
        let source = path.to_string_lossy().into_owned();
        insert_image_layer(ui.ctx(), state, name, source, decoded_image);
    }

    #[cfg(target_arch = "wasm32")]
    {
        if state.image_import_pending.get() {
            return;
        }
        state.image_import_pending.set(true);
        let pending = std::rc::Rc::clone(&state.pending_image_import);
        let ctx = ui.ctx().clone();
        wasm_bindgen_futures::spawn_local(async move {
            let result = async {
                let Some(file) = rfd::AsyncFileDialog::new()
                    .add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file()
                    .await
                else {
                    return Err("Image selection cancelled".to_owned());
                };
                let file_name = file.file_name();
                let path = std::path::Path::new(&file_name);
                let name = path
                    .file_stem()
                    .and_then(std::ffi::OsStr::to_str)
                    .unwrap_or("Media")
                    .to_owned();
                let mime = match path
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
                .to_owned();
                let bytes = file.read().await;
                if bytes.len() > 20 * 1024 * 1024 {
                    return Err("Image exceeds the 20 MiB shared-project limit".to_owned());
                }
                Ok((name, mime, bytes))
            }
            .await;
            *pending.borrow_mut() = Some(result);
            ctx.request_repaint();
        });
    }
}

#[cfg(target_arch = "wasm32")]
fn process_web_media_import(ui: &egui::Ui, state: &mut EditorState) {
    let result = state.pending_image_import.borrow_mut().take();
    let Some(result) = result else {
        return;
    };
    state.image_import_pending.set(false);
    match result {
        Ok((name, mime, bytes)) => {
            use base64::Engine;
            let source = format!(
                "data:{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&bytes)
            );
            match image::load_from_memory(&bytes) {
                Ok(image) => insert_image_layer(ui.ctx(), state, name, source, image),
                Err(error) => state.status = Some(format!("Could not decode image: {error}")),
            }
        }
        Err(error) if error == "Image selection cancelled" => {}
        Err(error) => state.status = Some(error),
    }
}

fn insert_image_layer(
    ctx: &egui::Context,
    state: &mut EditorState,
    name: String,
    source: String,
    decoded_image: image::DynamicImage,
) {
    let dimensions = [decoded_image.width(), decoded_image.height()];
    let preview_source = if source.starts_with("data:image/") {
        source.clone()
    } else {
        let bytes = match std::fs::read(&source) {
            Ok(bytes) => bytes,
            Err(error) => {
                state.status = Some(format!("Could not embed image for shared editing: {error}"));
                return;
            }
        };
        if bytes.len() > 20 * 1024 * 1024 {
            state.status = Some(
                "Image exceeds the 20 MiB limit for sharing between native and web editors"
                    .to_owned(),
            );
            return;
        }
        let mime = std::path::Path::new(&source)
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .map(str::to_ascii_lowercase)
            .map(|extension| match extension.as_str() {
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "bmp" => "image/bmp",
                _ => "image/png",
            })
            .unwrap_or("image/png");
        use base64::Engine;
        format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    };
    state.record_history();
    let media_id = crate::state::unique_id("media");
    let layer = crate::state::Layer::new(
        name.clone(),
        LayerKind::Media,
        "media",
        LayerKind::Media.timeline_color(),
        state.playhead_sec,
        state.duration_sec,
    );
    let layer_id = layer.id.clone();
    let fps = state.project.frame_rate.numerator.max(1) as f32
        / state.project.frame_rate.denominator.max(1) as f32;
    let clip_frames = (5.0 * fps).ceil().max(1.0) as u64;
    let start_frame = (state.playhead_sec.max(0.0) * fps).floor() as u64;
    let duration_ms = (clip_frames as f64 * 1000.0 / fps as f64).round() as u64;
    state.project.media.push(MediaRef {
        id: media_id.clone(),
        uri: source.clone(),
        kind: MediaKind::Image,
        duration_ms: Some(duration_ms),
        width: Some(dimensions[0]),
        height: Some(dimensions[1]),
        checksum_sha256: None,
    });
    state.project.tracks.push(Track {
        id: layer.id.clone(),
        name: name.clone(),
        kind: TrackKind::Video,
        muted: false,
        hidden: false,
        clips: vec![Clip {
            id: crate::state::unique_id("clip"),
            media_id,
            start_frame,
            duration_frames: clip_frames,
            source_in_ms: 0,
            source_out_ms: Some(duration_ms),
            playback_speed: Rational::ONE,
            reverse: false,
            effects: Vec::new(),
            keyframes: BTreeMap::new(),
        }],
    });
    state.duration_sec = state.duration_sec.max(state.playhead_sec + 5.0);
    state.selected_layer = Some(layer_id.clone());
    state.layers.insert(
        0,
        crate::state::Layer {
            source: Some(preview_source),
            scale: [1.0, 1.0],
            ..layer
        },
    );
    let rgba = decoded_image.to_rgba8();
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [dimensions[0] as usize, dimensions[1] as usize],
        rgba.as_raw(),
    );
    let texture = ctx.load_texture(name.clone(), color_image, egui::TextureOptions::LINEAR);
    state.image_previews.insert(layer_id, (texture, dimensions));
    state.dirty = true;
    state.status = Some(format!("Imported {name}"));
}

fn selected_index(state: &EditorState) -> Option<usize> {
    state
        .layers
        .iter()
        .position(|layer| Some(layer.id.as_str()) == state.selected_layer.as_deref())
}

fn parse_hex_color(value: &str) -> Option<Color32> {
    let hex = value.strip_prefix('#')?;
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    Some(Color32::from_rgb(
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        blending_opacity_track_rect, blending_shell_height, border_position_button_width,
        border_shadow_curve_button_width, border_shadow_main_width, border_shadow_shell_height,
        border_shadow_style_button_width, BlendMode, BorderShadowTab, BLEND_CATEGORIES,
        BORDER_SHADOW_CURVE_GAP, BORDER_SHADOW_LEFT_RAIL_WIDTH, BORDER_SHADOW_RAIL_GAP,
        BORDER_SHADOW_RIGHT_RAIL_WIDTH, BORDER_SHADOW_STYLE_GAP, BORDER_SHADOW_STYLE_SEPARATOR,
    };
    use eframe::egui::{Pos2, Rect};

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
