use crate::state::{
    fill_preview_key, BlendMode, BorderPosition, DrawTool, EditorState, FillMediaFit, FillMode,
    GradientStop, GradientType, Layer, LayerKind, LayerStroke,
};
use crate::theme;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use std::fmt::Write as FmtWrite;

const REFERENCE_STAGE_ASPECT: f32 = 16.0 / 10.6;

pub fn fit_stage(avail: Rect, aspect: f32, pad: f32) -> Rect {
    let safe_aspect = aspect.max(0.01);
    let width = (avail.width() - pad * 2.0).max(1.0);
    let height = (avail.height() - pad * 2.0).max(1.0);
    let (stage_width, stage_height) = if width / height > safe_aspect {
        (height * safe_aspect, height)
    } else {
        (width, width / safe_aspect)
    };
    Rect::from_center_size(
        avail.center(),
        Vec2::new(stage_width.max(1.0), stage_height.max(1.0)),
    )
}

pub fn draw(ui: &mut egui::Ui, state: &mut EditorState) {
    let area = ui.available_rect_before_wrap();
    let palette = theme::palette();
    let p_area = ui.painter_at(area);
    p_area.rect_filled(area, 0.0, palette.canvas);
    draw_workspace_grid(&p_area, area);
    let aspect = state.project.width as f32 / state.project.height.max(1) as f32;
    let frame_fit = fit_stage(area, REFERENCE_STAGE_ASPECT, 8.0);
    let frame = Rect::from_center_size(
        frame_fit.center(),
        frame_fit.size() * (state.zoom_pct as f32 / 100.0),
    );
    let stage = fit_stage(frame, aspect, 0.0);
    let frame_painter = ui.painter_at(frame);
    frame_painter.rect_filled(frame, 0.0, Color32::from_rgb(13, 15, 21));
    if state.show_grid {
        draw_stage_grid(&frame_painter, frame);
    }
    let p = ui.painter_at(stage);

    for layer in &state.layers {
        if layer.visible
            && state.playhead_sec >= layer.start_sec
            && state.playhead_sec < layer.end_sec
            && (state.camera_view || layer.kind != LayerKind::Camera)
        {
            draw_layer(&p, stage, layer, &state.image_previews);
        }
    }

    let drawing_target = state.tab == crate::state::InspectorTab::Drawing
        && state
            .selected()
            .is_some_and(|layer| layer.kind == LayerKind::Drawing);
    let stage_response = ui.allocate_rect(stage, Sense::click_and_drag());
    if drawing_target {
        if stage_response.drag_started() {
            if let Some(pointer) = stage_response.interact_pointer_pos() {
                let normalized = to_normalized(stage, pointer);
                state.record_history();
                let draw_tool = state.draw_tool;
                let brush_size = state.brush_size;
                let brush_color = state.brush_color;
                if let Some(layer) = state.selected_mut() {
                    if draw_tool == DrawTool::Eraser {
                        erase_near(layer, normalized, brush_size / stage.height().max(1.0));
                    } else {
                        layer.strokes.push(LayerStroke {
                            points: vec![normalized],
                            color: [
                                brush_color.r(),
                                brush_color.g(),
                                brush_color.b(),
                                brush_color.a(),
                            ],
                            size: brush_size / stage.height().max(1.0),
                        });
                    }
                    state.dirty = true;
                }
            }
        } else if stage_response.dragged() {
            if let Some(pointer) = stage_response.interact_pointer_pos() {
                let normalized = to_normalized(stage, pointer);
                let draw_tool = state.draw_tool;
                let brush_size = state.brush_size;
                if draw_tool == DrawTool::Eraser {
                    if let Some(layer) = state.selected_mut() {
                        erase_near(layer, normalized, brush_size / stage.height().max(1.0));
                    }
                } else if let Some(layer) = state.selected_mut() {
                    if let Some(stroke) = layer.strokes.last_mut() {
                        if stroke.points.last().is_none_or(|last| {
                            (last[0] - normalized[0]).abs() + (last[1] - normalized[1]).abs()
                                > 0.001
                        }) {
                            stroke.points.push(normalized);
                        }
                    }
                }
                state.dirty = true;
            }
        }
    }

    frame_painter.rect_stroke(
        frame,
        0.0,
        Stroke::new(1.0, Color32::from_white_alpha(34)),
        egui::StrokeKind::Inside,
    );
    let fit_badge = Rect::from_min_size(
        Pos2::new(area.left() + 10.0, area.top() + 10.0),
        Vec2::splat(26.0),
    );
    let response = ui.interact(
        fit_badge,
        ui.make_persistent_id("viewport-fit"),
        Sense::click(),
    );
    ui.painter_at(area)
        .rect_filled(fit_badge, 6.0, palette.panel);
    crate::widgets::paint_icon(
        &ui.painter_at(area),
        crate::widgets::Icon::Search,
        fit_badge.shrink(8.0),
        palette.accent,
    );
    if response.on_hover_text("Fit composition").clicked() {
        state.zoom_pct = 100;
    }
}

fn draw_workspace_grid(painter: &egui::Painter, area: Rect) {
    let mut x = area.left();
    while x <= area.right() {
        painter.line_segment(
            [Pos2::new(x, area.top()), Pos2::new(x, area.bottom())],
            Stroke::new(1.0, Color32::from_white_alpha(7)),
        );
        x += 28.0;
    }
    let mut y = area.top();
    while y <= area.bottom() {
        painter.line_segment(
            [Pos2::new(area.left(), y), Pos2::new(area.right(), y)],
            Stroke::new(1.0, Color32::from_white_alpha(7)),
        );
        y += 28.0;
    }
}

fn draw_stage_grid(painter: &egui::Painter, stage: Rect) {
    let step = 38.0;
    let mut x = stage.left();
    while x <= stage.right() {
        painter.line_segment(
            [Pos2::new(x, stage.top()), Pos2::new(x, stage.bottom())],
            Stroke::new(1.0, Color32::from_white_alpha(18)),
        );
        x += step;
    }
    let mut y = stage.top();
    while y <= stage.bottom() {
        painter.line_segment(
            [Pos2::new(stage.left(), y), Pos2::new(stage.right(), y)],
            Stroke::new(1.0, Color32::from_white_alpha(18)),
        );
        y += step;
    }
}

fn draw_layer(
    painter: &egui::Painter,
    stage: Rect,
    layer: &Layer,
    previews: &std::collections::HashMap<String, (egui::TextureHandle, [u32; 2])>,
) {
    let center = Pos2::new(
        stage.left() + layer.position[0].clamp(0.0, 1.0) * stage.width(),
        stage.top() + layer.position[1].clamp(0.0, 1.0) * stage.height(),
    );
    let size = Vec2::new(
        (layer.scale[0].abs() * stage.width()).clamp(1.0, stage.width()),
        (layer.scale[1].abs() * stage.height()).clamp(1.0, stage.height()),
    );
    if layer.fill_mode == FillMode::None
        && !layer.stroke_enabled
        && !layer.shadow_enabled
        && !(layer.border_added && layer.border_enabled)
    {
        return;
    }
    let color = blended_color(
        layer.color32(),
        Color32::from_rgb(13, 15, 21),
        layer.blend_mode,
    );
    let outline = layer.stroke_enabled.then(|| {
        Stroke::new(
            layer.stroke_width.clamp(0.0, 40.0),
            Color32::from_rgba_unmultiplied(
                layer.stroke_color[0],
                layer.stroke_color[1],
                layer.stroke_color[2],
                (f32::from(layer.stroke_color[3]) * layer.opacity.clamp(0.0, 1.0)).round() as u8,
            ),
        )
    });
    match layer.kind {
        LayerKind::Shape => {
            if layer.shadow_enabled && layer.shadow_alpha > 0.0 {
                let base_shadow = Color32::from_rgba_unmultiplied(
                    layer.shadow_color[0],
                    layer.shadow_color[1],
                    layer.shadow_color[2],
                    (f32::from(layer.shadow_color[3])
                        * layer.shadow_alpha.clamp(0.0, 1.0)
                        * layer.opacity.clamp(0.0, 1.0))
                    .round() as u8,
                );
                let blur = layer.shadow_size.clamp(0.0, 40.0);
                for step in (1..=4).rev() {
                    let fraction = step as f32 / 4.0;
                    let alpha = (f32::from(base_shadow.a()) * (0.1 + (1.0 - fraction) * 0.24))
                        .round() as u8;
                    let shadow = Color32::from_rgba_unmultiplied(
                        base_shadow.r(),
                        base_shadow.g(),
                        base_shadow.b(),
                        alpha,
                    );
                    let spread = blur * fraction * 0.45;
                    draw_shape(
                        painter,
                        center + Vec2::new(0.0, 6.0),
                        size + Vec2::splat(spread * 2.0),
                        layer.rotation,
                        &layer.shape,
                        ShapeStyle {
                            color: shadow,
                            outline: None,
                            outline_only: false,
                            stroke_kind: None,
                        },
                    );
                }
            }
            match layer.fill_mode {
                FillMode::Solid => draw_shape(
                    painter,
                    center,
                    size,
                    layer.rotation,
                    &layer.shape,
                    ShapeStyle {
                        color,
                        outline,
                        outline_only: false,
                        stroke_kind: None,
                    },
                ),
                FillMode::Gradient => {
                    draw_gradient_shape(
                        painter,
                        center,
                        size,
                        layer.rotation,
                        &layer.shape,
                        GradientStyle {
                            stops: &layer.gradient_stops,
                            gradient_type: layer.gradient_type,
                            angle: layer.gradient_angle,
                            opacity: layer.opacity,
                            blend_mode: layer.blend_mode,
                        },
                    );
                    draw_shape_outline(
                        painter,
                        center,
                        size,
                        layer.rotation,
                        &layer.shape,
                        outline,
                    );
                }
                FillMode::Media => {
                    draw_shape(
                        painter,
                        center,
                        size,
                        layer.rotation,
                        &layer.shape,
                        ShapeStyle {
                            color: Color32::from_rgba_unmultiplied(
                                0,
                                0,
                                0,
                                (layer.opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
                            ),
                            outline: None,
                            outline_only: false,
                            stroke_kind: None,
                        },
                    );
                    if let Some((texture, dimensions)) = previews.get(&fill_preview_key(&layer.id))
                    {
                        let image_size = if layer.fill_media_fit == FillMediaFit::Contain {
                            fit_image_size(size, dimensions)
                        } else {
                            size
                        };
                        let crop = if layer.fill_media_fit == FillMediaFit::Cover {
                            cover_uv(size, dimensions)
                        } else {
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
                        };
                        draw_textured_shape(
                            painter,
                            center,
                            image_size,
                            layer.rotation,
                            &layer.shape,
                            MediaStyle {
                                texture_id: texture.id(),
                                uv: crop,
                                opacity: layer.opacity,
                            },
                        );
                    }
                    draw_shape_outline(
                        painter,
                        center,
                        size,
                        layer.rotation,
                        &layer.shape,
                        outline,
                    );
                }
                FillMode::None => {
                    draw_shape_outline(
                        painter,
                        center,
                        size,
                        layer.rotation,
                        &layer.shape,
                        outline,
                    );
                }
            }
            if layer.border_added && layer.border_enabled && layer.border_width > 0.0 {
                let width = layer.border_width.clamp(0.0, 30.0);
                let border = Color32::from_rgba_unmultiplied(
                    layer.border_color[0],
                    layer.border_color[1],
                    layer.border_color[2],
                    (f32::from(layer.border_color[3]) * layer.opacity.clamp(0.0, 1.0)).round()
                        as u8,
                );
                draw_shape(
                    painter,
                    center,
                    size,
                    layer.rotation,
                    &layer.shape,
                    ShapeStyle {
                        color: Color32::TRANSPARENT,
                        outline: Some(Stroke::new(width, border)),
                        outline_only: true,
                        stroke_kind: Some(border_stroke_kind(layer.border_position)),
                    },
                );
            }
        }
        LayerKind::Text => {
            if layer.fill_mode == FillMode::None {
                return;
            }
            let font_size = (size.y * 0.36).clamp(12.0, 160.0);
            painter.text(
                center,
                Align2::CENTER_CENTER,
                &layer.text,
                FontId::proportional(font_size),
                color,
            );
        }
        LayerKind::Drawing => {
            draw_strokes(painter, stage, &layer.strokes, layer.opacity);
        }
        LayerKind::Camera => {
            let rect = Rect::from_center_size(center, size);
            painter.rect_stroke(rect, 0.0, Stroke::new(1.2, color), egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(center.x, rect.top()),
                    Pos2::new(center.x, rect.bottom()),
                ],
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 90),
                ),
            );
        }
        LayerKind::Null => {
            painter.circle_stroke(center, size.x.min(size.y) * 0.18, Stroke::new(1.4, color));
            painter.line_segment(
                [center - size * 0.12, center + size * 0.12],
                Stroke::new(1.4, color),
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - size.x * 0.12, center.y + size.y * 0.12),
                    Pos2::new(center.x + size.x * 0.12, center.y - size.y * 0.12),
                ],
                Stroke::new(1.4, color),
            );
        }
        LayerKind::Group => {}
        LayerKind::Media => {
            if let Some((texture, dimensions)) = previews.get(&layer.id) {
                let image_aspect = dimensions[0] as f32 / dimensions[1].max(1) as f32;
                let fitted = if image_aspect >= size.x / size.y.max(1.0) {
                    Vec2::new(size.x, size.x / image_aspect)
                } else {
                    Vec2::new(size.y * image_aspect, size.y)
                };
                painter.image(
                    texture.id(),
                    Rect::from_center_size(center, fitted),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::from_white_alpha(
                        (layer.opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
                    ),
                );
            }
        }
    }
}

struct ShapeStyle {
    color: Color32,
    outline: Option<Stroke>,
    outline_only: bool,
    stroke_kind: Option<egui::StrokeKind>,
}

fn draw_shape(
    painter: &egui::Painter,
    center: Pos2,
    size: Vec2,
    rotation: f32,
    shape: &str,
    style: ShapeStyle,
) {
    let outline = style.outline.unwrap_or(Stroke::NONE);
    let points = match shape {
        "Circle" => {
            let radius = size.x.min(size.y) * 0.5;
            if !style.outline_only {
                painter.circle_filled(center, radius, style.color);
            }
            if outline.width > 0.0 {
                let radius = match style.stroke_kind {
                    Some(egui::StrokeKind::Inside) => radius - outline.width * 0.5,
                    Some(egui::StrokeKind::Outside) => radius + outline.width * 0.5,
                    Some(egui::StrokeKind::Middle) | None => radius,
                };
                painter.circle_stroke(center, radius.max(0.0), outline);
            }
            return;
        }
        "Square" | "Rectangle" | "Rect" => {
            let rect = Rect::from_center_size(center, size);
            if rotation.abs() < f32::EPSILON && !style.outline_only {
                painter.rect_filled(rect, 2.0, style.color);
                if outline.width > 0.0 {
                    painter.rect_stroke(
                        rect,
                        2.0,
                        outline,
                        style.stroke_kind.unwrap_or(egui::StrokeKind::Inside),
                    );
                }
            } else {
                painter.add(Shape::convex_polygon(
                    rotate_points(rect_corners(center, size), center, rotation),
                    if style.outline_only {
                        Color32::TRANSPARENT
                    } else {
                        style.color
                    },
                    egui::epaint::PathStroke::new(outline.width, outline.color)
                        .with_kind(style.stroke_kind.unwrap_or(egui::StrokeKind::Middle)),
                ));
            }
            return;
        }
        "Rounded Rect" => {
            let rect = Rect::from_center_size(center, size);
            if !style.outline_only {
                painter.rect_filled(rect, 8.0, style.color);
            }
            if outline.width > 0.0 {
                painter.rect_stroke(
                    rect,
                    8.0,
                    outline,
                    style.stroke_kind.unwrap_or(egui::StrokeKind::Inside),
                );
            }
            return;
        }
        "Triangle" => vec![
            Pos2::new(center.x, center.y - size.y * 0.5),
            Pos2::new(center.x + size.x * 0.5, center.y + size.y * 0.5),
            Pos2::new(center.x - size.x * 0.5, center.y + size.y * 0.5),
        ],
        "Pie" | "Hexagon" | "Polygon" | "Arrow" | "Diamond" => {
            let local_points = match shape {
                "Pie" => {
                    let mut points = vec![Pos2::ZERO];
                    points.extend((0..=18).map(|index| {
                        let angle = -std::f32::consts::FRAC_PI_2
                            + index as f32 * std::f32::consts::TAU * 0.75 / 18.0;
                        Pos2::new(angle.cos() * 0.5, angle.sin() * 0.5)
                    }));
                    points
                }
                "Arrow" => vec![
                    Pos2::new(-0.5, -0.16),
                    Pos2::new(0.12, -0.16),
                    Pos2::new(0.12, -0.42),
                    Pos2::new(0.5, 0.0),
                    Pos2::new(0.12, 0.42),
                    Pos2::new(0.12, 0.16),
                    Pos2::new(-0.5, 0.16),
                ],
                "Diamond" => vec![
                    Pos2::new(0.0, -0.5),
                    Pos2::new(0.5, 0.0),
                    Pos2::new(0.0, 0.5),
                    Pos2::new(-0.5, 0.0),
                ],
                _ => {
                    let sides = if shape == "Hexagon" { 6 } else { 7 };
                    (0..sides)
                        .map(|index| {
                            let angle = -std::f32::consts::FRAC_PI_2
                                + index as f32 * std::f32::consts::TAU / sides as f32;
                            Pos2::new(angle.cos() * 0.5, angle.sin() * 0.5)
                        })
                        .collect()
                }
            };
            local_points
                .into_iter()
                .map(|point| Pos2::new(center.x + point.x * size.x, center.y + point.y * size.y))
                .collect()
        }
        "Star" => (0..10)
            .map(|index| {
                let angle =
                    -std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::PI / 5.0;
                let radius = if index % 2 == 0 { 0.5 } else { 0.23 };
                Pos2::new(
                    center.x + angle.cos() * size.x * radius,
                    center.y + angle.sin() * size.y * radius,
                )
            })
            .collect(),
        "Cross" => vec![
            Pos2::new(center.x - size.x * 0.16, center.y - size.y * 0.5),
            Pos2::new(center.x + size.x * 0.16, center.y - size.y * 0.5),
            Pos2::new(center.x + size.x * 0.16, center.y - size.y * 0.16),
            Pos2::new(center.x + size.x * 0.5, center.y - size.y * 0.16),
            Pos2::new(center.x + size.x * 0.5, center.y + size.y * 0.16),
            Pos2::new(center.x + size.x * 0.16, center.y + size.y * 0.16),
            Pos2::new(center.x + size.x * 0.16, center.y + size.y * 0.5),
            Pos2::new(center.x - size.x * 0.16, center.y + size.y * 0.5),
            Pos2::new(center.x - size.x * 0.16, center.y + size.y * 0.16),
            Pos2::new(center.x - size.x * 0.5, center.y + size.y * 0.16),
            Pos2::new(center.x - size.x * 0.5, center.y - size.y * 0.16),
            Pos2::new(center.x - size.x * 0.16, center.y - size.y * 0.16),
        ],
        _ => rect_corners(center, size),
    };
    painter.add(Shape::convex_polygon(
        rotate_points(points, center, rotation),
        if style.outline_only {
            Color32::TRANSPARENT
        } else {
            style.color
        },
        egui::epaint::PathStroke::new(outline.width, outline.color)
            .with_kind(style.stroke_kind.unwrap_or(egui::StrokeKind::Middle)),
    ));
}

fn draw_shape_outline(
    painter: &egui::Painter,
    center: Pos2,
    size: Vec2,
    rotation: f32,
    shape: &str,
    outline: Option<Stroke>,
) {
    if let Some(outline) = outline {
        draw_shape(
            painter,
            center,
            size,
            rotation,
            shape,
            ShapeStyle {
                color: Color32::TRANSPARENT,
                outline: Some(outline),
                outline_only: true,
                stroke_kind: None,
            },
        );
    }
}

fn shape_local_points(size: Vec2, shape: &str) -> Vec<Pos2> {
    let half = size * 0.5;
    match shape {
        "Circle" => {
            let radius = size.x.min(size.y) * 0.5;
            (0..64)
                .map(|index| {
                    let angle =
                        -std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::TAU / 64.0;
                    Pos2::new(angle.cos() * radius, angle.sin() * radius)
                })
                .collect()
        }
        "Rounded Rect" => {
            let radius = 8.0_f32.min(half.x).min(half.y);
            let mut points = Vec::with_capacity(20);
            for (center, start) in [
                (Pos2::new(half.x - radius, -half.y + radius), -90.0),
                (Pos2::new(half.x - radius, half.y - radius), 0.0),
                (Pos2::new(-half.x + radius, half.y - radius), 90.0),
                (Pos2::new(-half.x + radius, -half.y + radius), 180.0),
            ] {
                for step in 0..=4 {
                    let angle = (start + 90.0 * step as f32 / 4.0).to_radians();
                    points.push(Pos2::new(
                        center.x + radius * angle.cos(),
                        center.y + radius * angle.sin(),
                    ));
                }
            }
            points
        }
        "Triangle" => vec![
            Pos2::new(0.0, -half.y),
            Pos2::new(half.x, half.y),
            Pos2::new(-half.x, half.y),
        ],
        "Pie" => {
            let mut points = vec![Pos2::ZERO];
            points.extend((0..=36).map(|index| {
                let angle = -std::f32::consts::FRAC_PI_2
                    + index as f32 * std::f32::consts::TAU * 0.75 / 36.0;
                Pos2::new(angle.cos() * half.x, angle.sin() * half.y)
            }));
            points
        }
        "Hexagon" | "Polygon" => {
            let sides = if shape == "Hexagon" { 6 } else { 7 };
            (0..sides)
                .map(|index| {
                    let angle = -std::f32::consts::FRAC_PI_2
                        + index as f32 * std::f32::consts::TAU / sides as f32;
                    Pos2::new(angle.cos() * half.x, angle.sin() * half.y)
                })
                .collect()
        }
        "Arrow" => [
            (-0.5, -0.16),
            (0.12, -0.16),
            (0.12, -0.42),
            (0.5, 0.0),
            (0.12, 0.42),
            (0.12, 0.16),
            (-0.5, 0.16),
        ]
        .map(|(x, y)| Pos2::new(x * size.x, y * size.y))
        .to_vec(),
        "Diamond" => vec![
            Pos2::new(0.0, -half.y),
            Pos2::new(half.x, 0.0),
            Pos2::new(0.0, half.y),
            Pos2::new(-half.x, 0.0),
        ],
        "Star" => (0..10)
            .map(|index| {
                let angle =
                    -std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::PI / 5.0;
                let radius = if index % 2 == 0 { 0.5 } else { 0.23 };
                Pos2::new(angle.cos() * size.x * radius, angle.sin() * size.y * radius)
            })
            .collect(),
        "Cross" => [
            (-0.16, -0.5),
            (0.16, -0.5),
            (0.16, -0.16),
            (0.5, -0.16),
            (0.5, 0.16),
            (0.16, 0.16),
            (0.16, 0.5),
            (-0.16, 0.5),
            (-0.16, 0.16),
            (-0.5, 0.16),
            (-0.5, -0.16),
            (-0.16, -0.16),
        ]
        .map(|(x, y)| Pos2::new(x * size.x, y * size.y))
        .to_vec(),
        _ => vec![
            Pos2::new(-half.x, -half.y),
            Pos2::new(half.x, -half.y),
            Pos2::new(half.x, half.y),
            Pos2::new(-half.x, half.y),
        ],
    }
}

fn world_point(center: Pos2, local: Pos2, rotation: f32) -> Pos2 {
    let (sin, cos) = rotation.to_radians().sin_cos();
    center + Vec2::new(local.x * cos - local.y * sin, local.x * sin + local.y * cos)
}

struct GradientStyle<'a> {
    stops: &'a [GradientStop; 2],
    gradient_type: GradientType,
    angle: f32,
    opacity: f32,
    blend_mode: BlendMode,
}

fn draw_gradient_shape(
    painter: &egui::Painter,
    center: Pos2,
    size: Vec2,
    rotation: f32,
    shape: &str,
    gradient: GradientStyle<'_>,
) {
    let points = shape_local_points(size, shape);
    if points.len() < 3 {
        return;
    }
    let background = Color32::from_rgb(13, 15, 21);
    let mut mesh = egui::Mesh::default();
    let center_color = gradient_color_at(
        gradient.stops,
        gradient.gradient_type,
        gradient.angle,
        0.5,
        0.5,
        gradient.opacity,
    );
    mesh.colored_vertex(
        center,
        blended_color(center_color, background, gradient.blend_mode),
    );
    for local in &points {
        let u = (local.x / size.x.max(1.0) + 0.5).clamp(0.0, 1.0);
        let v = (local.y / size.y.max(1.0) + 0.5).clamp(0.0, 1.0);
        let color = gradient_color_at(
            gradient.stops,
            gradient.gradient_type,
            gradient.angle,
            u,
            v,
            gradient.opacity,
        );
        mesh.colored_vertex(
            world_point(center, *local, rotation),
            blended_color(color, background, gradient.blend_mode),
        );
    }
    for index in 0..points.len() {
        let current = index as u32 + 1;
        let next = ((index + 1) % points.len()) as u32 + 1;
        mesh.add_triangle(0, current, next);
    }
    painter.add(Shape::mesh(mesh));
}

fn gradient_color_at(
    stops: &[GradientStop; 2],
    gradient_type: GradientType,
    angle: f32,
    u: f32,
    v: f32,
    opacity: f32,
) -> Color32 {
    let t = match gradient_type {
        GradientType::Linear => {
            let radians = angle.to_radians();
            let direction = (radians.sin(), -radians.cos());
            let projection = (u - 0.5) * direction.0 + (v - 0.5) * direction.1;
            let extent = 0.5 * (direction.0.abs() + direction.1.abs()).max(f32::EPSILON);
            (projection / extent + 0.5).clamp(0.0, 1.0)
        }
        GradientType::Radial => (((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt()
            / std::f32::consts::FRAC_1_SQRT_2)
            .clamp(0.0, 1.0),
        GradientType::Sweep => {
            let degrees = (u - 0.5).atan2(0.5 - v).to_degrees();
            (degrees - angle).rem_euclid(360.0) / 360.0
        }
    };
    let mut sorted = *stops;
    sorted.sort_by(|left, right| left.position.total_cmp(&right.position));
    let start = sorted[0].position.clamp(0.0, 100.0) / 100.0;
    let end = sorted[1].position.clamp(0.0, 100.0) / 100.0;
    let ratio = if t <= start {
        0.0
    } else if t >= end || end <= start {
        1.0
    } else {
        (t - start) / (end - start)
    };
    let rgba: [u8; 4] = std::array::from_fn(|index| {
        (f32::from(sorted[0].color[index])
            + (f32::from(sorted[1].color[index]) - f32::from(sorted[0].color[index])) * ratio)
            .round()
            .clamp(0.0, 255.0) as u8
    });
    Color32::from_rgba_unmultiplied(
        rgba[0],
        rgba[1],
        rgba[2],
        (f32::from(rgba[3]) * opacity.clamp(0.0, 1.0)).round() as u8,
    )
}

fn fit_image_size(size: Vec2, dimensions: &[u32; 2]) -> Vec2 {
    let image_aspect = dimensions[0].max(1) as f32 / dimensions[1].max(1) as f32;
    let shape_aspect = size.x / size.y.max(1.0);
    if image_aspect >= shape_aspect {
        Vec2::new(size.x, size.x / image_aspect)
    } else {
        Vec2::new(size.y * image_aspect, size.y)
    }
}

fn cover_uv(size: Vec2, dimensions: &[u32; 2]) -> Rect {
    let image_aspect = dimensions[0].max(1) as f32 / dimensions[1].max(1) as f32;
    let shape_aspect = size.x / size.y.max(1.0);
    if image_aspect > shape_aspect {
        let visible_width = (shape_aspect / image_aspect).clamp(0.0, 1.0);
        let left = (1.0 - visible_width) * 0.5;
        Rect::from_min_max(Pos2::new(left, 0.0), Pos2::new(left + visible_width, 1.0))
    } else {
        let visible_height = (image_aspect / shape_aspect).clamp(0.0, 1.0);
        let top = (1.0 - visible_height) * 0.5;
        Rect::from_min_max(Pos2::new(0.0, top), Pos2::new(1.0, top + visible_height))
    }
}

struct MediaStyle {
    texture_id: egui::TextureId,
    uv: Rect,
    opacity: f32,
}

fn border_stroke_kind(position: BorderPosition) -> egui::StrokeKind {
    match position {
        BorderPosition::Inside => egui::StrokeKind::Inside,
        BorderPosition::Center => egui::StrokeKind::Middle,
        BorderPosition::Outside => egui::StrokeKind::Outside,
    }
}

fn draw_textured_shape(
    painter: &egui::Painter,
    center: Pos2,
    size: Vec2,
    rotation: f32,
    shape: &str,
    media: MediaStyle,
) {
    let points = shape_local_points(size, shape);
    if points.len() < 3 {
        return;
    }
    let mut mesh = egui::Mesh::with_texture(media.texture_id);
    let tint = Color32::from_white_alpha((media.opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
    let uv_at = |local: Pos2| {
        Pos2::new(
            media.uv.left() + (local.x / size.x.max(1.0) + 0.5) * media.uv.width(),
            media.uv.top() + (local.y / size.y.max(1.0) + 0.5) * media.uv.height(),
        )
    };
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: media.uv.center(),
        color: tint,
    });
    for local in &points {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: world_point(center, *local, rotation),
            uv: uv_at(*local),
            color: tint,
        });
    }
    for index in 0..points.len() {
        mesh.add_triangle(0, index as u32 + 1, ((index + 1) % points.len()) as u32 + 1);
    }
    painter.add(Shape::mesh(mesh));
}

fn blended_color(color: Color32, background: Color32, mode: BlendMode) -> Color32 {
    let source = [
        f32::from(color.r()) / 255.0,
        f32::from(color.g()) / 255.0,
        f32::from(color.b()) / 255.0,
    ];
    let backdrop = [
        f32::from(background.r()) / 255.0,
        f32::from(background.g()) / 255.0,
        f32::from(background.b()) / 255.0,
    ];
    let luminance = |rgb: [f32; 3]| 0.3 * rgb[0] + 0.59 * rgb[1] + 0.11 * rgb[2];
    let saturation = |rgb: [f32; 3]| {
        rgb.into_iter().fold(f32::NEG_INFINITY, f32::max)
            - rgb.into_iter().fold(f32::INFINITY, f32::min)
    };
    let set_saturation = |mut rgb: [f32; 3], saturation: f32| {
        let mut order = [(0, rgb[0]), (1, rgb[1]), (2, rgb[2])];
        order.sort_by(|left, right| left.1.total_cmp(&right.1));
        let (min_index, min) = order[0];
        let (mid_index, mid) = order[1];
        let (max_index, max) = order[2];
        if max > min {
            rgb[min_index] = 0.0;
            rgb[mid_index] = (mid - min) * saturation / (max - min);
            rgb[max_index] = saturation;
        } else {
            rgb = [0.0; 3];
        }
        rgb
    };
    let clip_color = |mut rgb: [f32; 3]| {
        let lum = luminance(rgb);
        let min = rgb.into_iter().fold(f32::INFINITY, f32::min);
        let max = rgb.into_iter().fold(f32::NEG_INFINITY, f32::max);
        if min < 0.0 {
            for value in &mut rgb {
                *value = lum + (*value - lum) * lum / (lum - min);
            }
        }
        if max > 1.0 {
            for value in &mut rgb {
                *value = lum + (*value - lum) * (1.0 - lum) / (max - lum);
            }
        }
        rgb
    };
    let set_luminance = |mut rgb: [f32; 3], target_luminance: f32| {
        let offset = target_luminance - luminance(rgb);
        for value in &mut rgb {
            *value += offset;
        }
        clip_color(rgb)
    };
    let dodge = |source: f32, backdrop: f32| {
        if source >= 1.0 {
            1.0
        } else {
            (backdrop / (1.0 - source)).min(1.0)
        }
    };
    let burn = |source: f32, backdrop: f32| {
        if source <= 0.0 {
            0.0
        } else {
            1.0 - ((1.0 - backdrop) / source).min(1.0)
        }
    };
    let soft_light = |source: f32, backdrop: f32| {
        if source <= 0.5 {
            backdrop - (1.0 - 2.0 * source) * backdrop * (1.0 - backdrop)
        } else {
            let curve = if backdrop <= 0.25 {
                ((16.0 * backdrop - 12.0) * backdrop + 4.0) * backdrop
            } else {
                backdrop.sqrt()
            };
            backdrop + (2.0 * source - 1.0) * (curve - backdrop)
        }
    };
    let channel = |source: f32, backdrop: f32| match mode {
        BlendMode::Normal | BlendMode::Mask => source,
        BlendMode::Multiply => source * backdrop,
        BlendMode::Screen => source + backdrop - source * backdrop,
        BlendMode::LinearDodge => (source + backdrop).min(1.0),
        BlendMode::Overlay | BlendMode::SoftOverlay => {
            if backdrop <= 0.5 {
                2.0 * source * backdrop
            } else {
                1.0 - 2.0 * (1.0 - source) * (1.0 - backdrop)
            }
        }
        BlendMode::Darken => source.min(backdrop),
        BlendMode::Lighten => source.max(backdrop),
        BlendMode::ColorBurn => burn(source, backdrop),
        BlendMode::LinearBurn => (source + backdrop - 1.0).max(0.0),
        BlendMode::ColorDodge => dodge(source, backdrop),
        BlendMode::SoftLight => soft_light(source, backdrop),
        BlendMode::HardLight => {
            if source <= 0.5 {
                2.0 * source * backdrop
            } else {
                1.0 - 2.0 * (1.0 - source) * (1.0 - backdrop)
            }
        }
        BlendMode::VividLight => {
            if source <= 0.5 {
                burn(2.0 * source, backdrop)
            } else {
                dodge(2.0 * (source - 0.5), backdrop)
            }
        }
        BlendMode::LinearLight => (backdrop + 2.0 * source - 1.0).clamp(0.0, 1.0),
        BlendMode::PinLight => {
            if source <= 0.5 {
                backdrop.min(2.0 * source)
            } else {
                backdrop.max(2.0 * source - 1.0)
            }
        }
        BlendMode::Difference => (source - backdrop).abs(),
        BlendMode::Exclusion | BlendMode::Exclude => source + backdrop - 2.0 * source * backdrop,
        BlendMode::Subtract => (backdrop - source).max(0.0),
        BlendMode::Divide => {
            if source <= f32::EPSILON {
                1.0
            } else {
                (backdrop / source).min(1.0)
            }
        }
        BlendMode::DarkerColor
        | BlendMode::LighterColor
        | BlendMode::Hue
        | BlendMode::Saturation
        | BlendMode::Color
        | BlendMode::Luminance => source,
    };
    let rgb = match mode {
        BlendMode::DarkerColor => {
            if luminance(source) < luminance(backdrop) {
                source
            } else {
                backdrop
            }
        }
        BlendMode::LighterColor => {
            if luminance(source) > luminance(backdrop) {
                source
            } else {
                backdrop
            }
        }
        BlendMode::Hue => set_luminance(
            set_saturation(source, saturation(backdrop)),
            luminance(backdrop),
        ),
        BlendMode::Saturation => set_luminance(
            set_saturation(backdrop, saturation(source)),
            luminance(backdrop),
        ),
        BlendMode::Color => set_luminance(source, luminance(backdrop)),
        BlendMode::Luminance => set_luminance(backdrop, luminance(source)),
        _ => [
            channel(source[0], backdrop[0]),
            channel(source[1], backdrop[1]),
            channel(source[2], backdrop[2]),
        ],
    };
    Color32::from_rgba_unmultiplied(
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        color.a(),
    )
}

fn rect_corners(center: Pos2, size: Vec2) -> Vec<Pos2> {
    let half = size * 0.5;
    vec![
        center + Vec2::new(-half.x, -half.y),
        center + Vec2::new(half.x, -half.y),
        center + Vec2::new(half.x, half.y),
        center + Vec2::new(-half.x, half.y),
    ]
}

fn rotate_points(points: Vec<Pos2>, center: Pos2, angle: f32) -> Vec<Pos2> {
    let (sin, cos) = angle.to_radians().sin_cos();
    points
        .into_iter()
        .map(|point| {
            let delta = point - center;
            center + Vec2::new(delta.x * cos - delta.y * sin, delta.x * sin + delta.y * cos)
        })
        .collect()
}

fn draw_strokes(painter: &egui::Painter, stage: Rect, strokes: &[LayerStroke], opacity: f32) {
    for stroke in strokes {
        let color = Color32::from_rgba_unmultiplied(
            stroke.color[0],
            stroke.color[1],
            stroke.color[2],
            (f32::from(stroke.color[3]) * opacity.clamp(0.0, 1.0)).round() as u8,
        );
        let points = stroke
            .points
            .iter()
            .map(|point| {
                Pos2::new(
                    stage.left() + point[0].clamp(0.0, 1.0) * stage.width(),
                    stage.top() + point[1].clamp(0.0, 1.0) * stage.height(),
                )
            })
            .collect::<Vec<_>>();
        let width = stroke.size.max(0.001) * stage.height();
        if points.len() == 1 {
            painter.circle_filled(points[0], width * 0.5, color);
        } else if points.len() > 1 {
            painter.add(Shape::line(points, Stroke::new(width, color)));
        }
    }
}

fn to_normalized(stage: Rect, point: Pos2) -> [f32; 2] {
    [
        ((point.x - stage.left()) / stage.width()).clamp(0.0, 1.0),
        ((point.y - stage.top()) / stage.height()).clamp(0.0, 1.0),
    ]
}

fn erase_near(layer: &mut Layer, point: [f32; 2], radius: f32) {
    layer.strokes.retain(|stroke| {
        !stroke.points.iter().any(|sample| {
            let dx = sample[0] - point[0];
            let dy = sample[1] - point[1];
            dx * dx + dy * dy <= radius * radius
        })
    });
}

pub fn export_svg(state: &EditorState) -> Result<String, String> {
    let width = state.project.width as f32;
    let height = state.project.height as f32;
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        state.project.width, state.project.height, state.project.width, state.project.height
    );
    for layer in &state.layers {
        if !layer.visible
            || state.playhead_sec < layer.start_sec
            || state.playhead_sec >= layer.end_sec
        {
            continue;
        }
        let x = layer.position[0].clamp(0.0, 1.0) * width;
        let y = layer.position[1].clamp(0.0, 1.0) * height;
        let layer_width = layer.scale[0].abs() * width;
        let layer_height = layer.scale[1].abs() * height;
        let color = format!(
            "#{:02X}{:02X}{:02X}",
            layer.color[0], layer.color[1], layer.color[2]
        );
        let opacity =
            (f32::from(layer.color[3]) / 255.0 * layer.opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
        match layer.kind {
            LayerKind::Shape => {
                write!(
                    svg,
                    r#"<g transform="translate({x:.3} {y:.3}) rotate({:.3})" fill="{color}" fill-opacity="{opacity:.4}">"#,
                    layer.rotation
                )
                .expect("writing to a String cannot fail");
                match layer.shape.as_str() {
                    "Circle" => write!(
                        svg,
                        r#"<ellipse rx="{:.3}" ry="{:.3}"/>"#,
                        layer_width * 0.5,
                        layer_height * 0.5
                    ),
                    "Triangle" => write!(
                        svg,
                        r#"<polygon points="0,{:.3} {:.3},{:.3} {:.3},{:.3}"/>"#,
                        -layer_height * 0.5,
                        layer_width * 0.5,
                        layer_height * 0.5,
                        -layer_width * 0.5,
                        layer_height * 0.5
                    ),
                    "Pie" => write!(
                        svg,
                        r#"<path d="M 0 0 L 0 -{:.3} A {:.3} {:.3} 0 1 1 -{:.3} 0 Z"/>"#,
                        layer_height * 0.5,
                        layer_width * 0.5,
                        layer_height * 0.5,
                        layer_width * 0.5
                    ),
                    "Hexagon" | "Polygon" | "Arrow" => {
                        let points = match layer.shape.as_str() {
                            "Arrow" => [
                                (-0.5, -0.16),
                                (0.12, -0.16),
                                (0.12, -0.42),
                                (0.5, 0.0),
                                (0.12, 0.42),
                                (0.12, 0.16),
                                (-0.5, 0.16),
                            ]
                            .iter()
                            .map(|(px, py)| {
                                format!("{:.3},{:.3}", px * layer_width, py * layer_height)
                            })
                            .collect::<Vec<_>>()
                            .join(" "),
                            _ => {
                                let sides = if layer.shape == "Hexagon" { 6 } else { 7 };
                                (0..sides)
                                    .map(|index| {
                                        let angle = -std::f32::consts::FRAC_PI_2
                                            + index as f32 * std::f32::consts::TAU
                                                / sides as f32;
                                        format!(
                                            "{:.3},{:.3}",
                                            angle.cos() * layer_width * 0.5,
                                            angle.sin() * layer_height * 0.5
                                        )
                                    })
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            }
                        };
                        write!(svg, r#"<polygon points="{points}"/>"#)
                    }
                    "Star" => {
                        let points = (0..10)
                            .map(|index| {
                                let angle = -std::f32::consts::FRAC_PI_2
                                    + index as f32 * std::f32::consts::PI / 5.0;
                                let radius = if index % 2 == 0 { 0.5 } else { 0.23 };
                                format!(
                                    "{:.3},{:.3}",
                                    angle.cos() * layer_width * radius,
                                    angle.sin() * layer_height * radius
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(" ");
                        write!(svg, r#"<polygon points="{points}"/>"#)
                    }
                    "Cross" => {
                        let points = [
                            (-0.16, -0.5),
                            (0.16, -0.5),
                            (0.16, -0.16),
                            (0.5, -0.16),
                            (0.5, 0.16),
                            (0.16, 0.16),
                            (0.16, 0.5),
                            (-0.16, 0.5),
                            (-0.16, 0.16),
                            (-0.5, 0.16),
                            (-0.5, -0.16),
                            (-0.16, -0.16),
                        ]
                        .iter()
                        .map(|(px, py)| {
                            format!("{:.3},{:.3}", px * layer_width, py * layer_height)
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                        write!(svg, r#"<polygon points="{points}"/>"#)
                    }
                    _ => write!(
                        svg,
                        r#"<rect x="{:.3}" y="{:.3}" width="{layer_width:.3}" height="{layer_height:.3}"/>"#,
                        -layer_width * 0.5,
                        -layer_height * 0.5
                    ),
                }
                .map_err(|error| error.to_string())?;
                svg.push_str("</g>");
            }
            LayerKind::Text => {
                write!(
                    svg,
                    r#"<text x="{x:.3}" y="{y:.3}" fill="{color}" fill-opacity="{opacity:.4}" text-anchor="middle" dominant-baseline="central" font-size="{:.3}" transform="rotate({:.3} {x:.3} {y:.3})">{}</text>"#,
                    (layer_height * 0.36).clamp(12.0, 160.0),
                    layer.rotation,
                    escape_xml(&layer.text)
                )
                .expect("writing to a String cannot fail");
            }
            LayerKind::Drawing => {
                for stroke in &layer.strokes {
                    if stroke.points.is_empty() {
                        continue;
                    }
                    let path = stroke
                        .points
                        .iter()
                        .enumerate()
                        .map(|(index, point)| {
                            format!(
                                "{} {:.3} {:.3}",
                                if index == 0 { "M" } else { "L" },
                                point[0].clamp(0.0, 1.0) * width,
                                point[1].clamp(0.0, 1.0) * height
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    write!(
                        svg,
                        r##"<path d="{path}" fill="none" stroke="#{:02X}{:02X}{:02X}" stroke-opacity="{:.4}" stroke-width="{:.3}" stroke-linecap="round" stroke-linejoin="round"/>"##,
                        stroke.color[0],
                        stroke.color[1],
                        stroke.color[2],
                        f32::from(stroke.color[3]) / 255.0,
                        stroke.size * height
                    )
                    .expect("writing to a String cannot fail");
                }
            }
            LayerKind::Camera => {
                write!(
                    svg,
                    r#"<g transform="translate({x:.3} {y:.3}) rotate({:.3})" fill="none" stroke="{color}" stroke-opacity="{opacity:.4}"><rect x="{:.3}" y="{:.3}" width="{layer_width:.3}" height="{layer_height:.3}"/><path d="M 0 -{:.3} V {:.3}"/></g>"#,
                    layer.rotation,
                    -layer_width * 0.5,
                    -layer_height * 0.5,
                    layer_height * 0.5,
                    layer_height * 0.5
                )
                .expect("writing to a String cannot fail");
            }
            LayerKind::Null => {
                write!(
                    svg,
                    r#"<g transform="translate({x:.3} {y:.3})" fill="none" stroke="{color}" stroke-opacity="{opacity:.4}"><circle r="{:.3}"/><path d="M -{:.3} -{:.3} L {:.3} {:.3} M {:.3} -{:.3} L -{:.3} {:.3}"/></g>"#,
                    layer_width.min(layer_height) * 0.18,
                    layer_width * 0.12,
                    layer_height * 0.12,
                    layer_width * 0.12,
                    layer_height * 0.12,
                    layer_width * 0.12,
                    layer_height * 0.12,
                    layer_width * 0.12,
                    layer_height * 0.12
                )
                .expect("writing to a String cannot fail");
            }
            LayerKind::Media => {
                let source = layer
                    .source
                    .as_deref()
                    .ok_or_else(|| format!("Media layer '{}' has no source path", layer.name))?;
                let source = std::path::Path::new(source)
                    .canonicalize()
                    .map_err(|error| {
                        format!("Could not resolve media '{}': {error}", layer.name)
                    })?;
                let href = format!("file://{}", escape_uri(&source.to_string_lossy()));
                write!(
                    svg,
                    r#"<image x="{:.3}" y="{:.3}" width="{layer_width:.3}" height="{layer_height:.3}" opacity="{opacity:.4}" preserveAspectRatio="xMidYMid meet" href="{}"/>"#,
                    x - layer_width * 0.5,
                    y - layer_height * 0.5,
                    escape_xml(&href)
                )
                .expect("writing to a String cannot fail");
            }
            LayerKind::Group => {}
        }
    }
    svg.push_str("</svg>");
    Ok(svg)
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_uri(value: &str) -> String {
    value
        .replace('%', "%25")
        .replace(' ', "%20")
        .replace('#', "%23")
        .replace('?', "%3F")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_modes_apply_channel_math_and_keep_source_alpha() {
        let source = Color32::from_rgba_unmultiplied(128, 128, 128, 255);
        let backdrop = Color32::from_rgb(128, 128, 128);

        assert_eq!(
            blended_color(source, backdrop, BlendMode::Multiply),
            Color32::from_rgba_unmultiplied(64, 64, 64, 255)
        );
        assert_eq!(
            blended_color(source, backdrop, BlendMode::Screen),
            Color32::from_rgba_unmultiplied(192, 192, 192, 255)
        );
        assert_eq!(
            blended_color(source, backdrop, BlendMode::SoftLight),
            Color32::from_rgba_unmultiplied(128, 128, 128, 255)
        );
        assert_eq!(
            blended_color(Color32::WHITE, backdrop, BlendMode::Mask),
            Color32::WHITE
        );
    }

    #[test]
    fn divide_blend_handles_zero_source_without_non_finite_results() {
        assert_eq!(
            blended_color(Color32::BLACK, Color32::WHITE, BlendMode::Divide),
            Color32::WHITE
        );
    }

    #[test]
    fn fitted_stage_stays_inside_available_area_and_preserves_aspect() {
        let cases = [
            (
                Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1200.0, 500.0)),
                16.0 / 9.0,
            ),
            (
                Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::new(600.0, 900.0)),
                4.0 / 3.0,
            ),
        ];
        for (available, aspect) in cases {
            let fitted = fit_stage(available, aspect, 16.0);
            assert!(available.contains_rect(fitted));
            assert!((fitted.width() / fitted.height() - aspect).abs() < 0.001);
            assert_eq!(fitted.center(), available.center());
        }
    }

    #[test]
    fn editor_frame_matches_reference_and_preserves_project_aspect_inside() {
        let available = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 700.0));
        let frame = fit_stage(available, REFERENCE_STAGE_ASPECT, 8.0);
        let composition = fit_stage(frame, 16.0 / 9.0, 0.0);

        assert!(available.contains_rect(frame));
        assert!(frame.contains_rect(composition));
        assert!((frame.width() / frame.height() - REFERENCE_STAGE_ASPECT).abs() < 0.001);
        assert!((composition.width() / composition.height() - 16.0 / 9.0).abs() < 0.001);
        assert!(composition.height() < frame.height());
    }

    #[test]
    fn gradient_stops_interpolate_and_linear_angle_controls_direction() {
        let stops = [
            GradientStop {
                position: 0.0,
                color: [0, 0, 0, 255],
            },
            GradientStop {
                position: 100.0,
                color: [255, 255, 255, 255],
            },
        ];
        let midpoint = gradient_color_at(&stops, GradientType::Linear, 90.0, 0.5, 0.5, 1.0);
        let left = gradient_color_at(&stops, GradientType::Linear, 90.0, 0.0, 0.5, 1.0);
        let right = gradient_color_at(&stops, GradientType::Linear, 90.0, 1.0, 0.5, 1.0);

        assert_eq!(midpoint, Color32::from_rgb(128, 128, 128));
        assert_eq!(left, Color32::BLACK);
        assert_eq!(right, Color32::WHITE);
    }

    #[test]
    fn media_fit_calculates_contain_size_and_cover_crop() {
        let square = Vec2::new(100.0, 100.0);
        let landscape_image = [200, 100];
        let contained = fit_image_size(square, &landscape_image);
        let crop = cover_uv(square, &landscape_image);

        assert_eq!(contained, Vec2::new(100.0, 50.0));
        assert!((crop.left() - 0.25).abs() < f32::EPSILON);
        assert!((crop.right() - 0.75).abs() < f32::EPSILON);
        assert_eq!(crop.top(), 0.0);
        assert_eq!(crop.bottom(), 1.0);
    }

    #[test]
    fn border_positions_map_to_real_stroke_alignment() {
        assert_eq!(
            border_stroke_kind(BorderPosition::Inside),
            egui::StrokeKind::Inside
        );
        assert_eq!(
            border_stroke_kind(BorderPosition::Center),
            egui::StrokeKind::Middle
        );
        assert_eq!(
            border_stroke_kind(BorderPosition::Outside),
            egui::StrokeKind::Outside
        );
    }

    #[test]
    fn svg_export_contains_only_real_active_layers() {
        let mut project = exoalign_shared::project::Project::new(
            "svg-test",
            "Blank",
            1920,
            1080,
            exoalign_shared::project::FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        project.duration_frames = 480;
        let mut state = EditorState::new(project, None);
        state.add_layer(
            LayerKind::Shape,
            "Rectangle",
            "Rectangle",
            Color32::from_rgb(0, 200, 150),
        );
        let svg = export_svg(&state).unwrap();
        assert!(svg.contains("<rect"));
        assert!(!svg.contains("Earth"));
        assert!(!svg.contains("Draw directly on"));
    }

    #[test]
    fn added_shapes_export_to_their_own_geometry() {
        let project = exoalign_shared::project::Project::new(
            "shape-test",
            "Shapes",
            1920,
            1080,
            exoalign_shared::project::FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        let mut state = EditorState::new(project, None);
        for name in ["Pie", "Hexagon", "Arrow", "Polygon"] {
            state.add_layer(LayerKind::Shape, name, name, Color32::from_rgb(0, 200, 150));
        }

        let svg = export_svg(&state).unwrap();
        assert_eq!(svg.matches("<path").count(), 1);
        assert_eq!(svg.matches("<polygon").count(), 3);
        assert_eq!(svg.matches("<rect").count(), 0);
    }
}
