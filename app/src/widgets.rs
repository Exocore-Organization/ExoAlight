use crate::theme;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Back,
    ArrowLeft,
    Mask,
    Grid,
    Layers,
    Brand,
    Camera,
    CameraFilled,
    Undo,
    Redo,
    Play,
    Pause,
    Loop,
    Start,
    End,
    Bookmark,
    Keyframe,
    Curve,
    PlayOutline,
    Speed,
    Transform,
    Effects,
    TrimLeft,
    Split,
    TrimRight,
    Audio,
    Close,
    Settings,
    Export,
    Drawing,
    Search,
    Eye,
    Delete,
    Duplicate,
    Pencil,
    Brush,
    Eraser,
    Circle,
    Square,
    Triangle,
    Star,
    Pie,
    Hexagon,
    Arrow,
    Polygon,
    Cross,
    Text,
    Group,
    Null,
    ColorFill,
    BorderShadow,
    Blend,
    EditShape,
}

pub fn icon_button(ui: &mut egui::Ui, icon: Icon, active: bool, tooltip: &str) -> Response {
    let palette = theme::palette();
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    let bg = if active {
        palette.accent.gamma_multiply(0.1)
    } else if response.hovered() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 15)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 7.0, bg);
    paint_icon(
        ui.painter(),
        icon,
        rect.shrink(8.0),
        if !enabled {
            Color32::from_rgb(70, 78, 98)
        } else if active {
            palette.accent
        } else {
            palette.text_muted
        },
    );
    response.on_hover_text(tooltip)
}

pub fn zoom_pill(ui: &mut egui::Ui, zoom_pct: u16) -> (bool, bool) {
    let palette = theme::palette();
    let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 65.0), Sense::hover());
    let rect = outer_rect.shrink2(Vec2::new(0.0, 4.0));
    ui.painter()
        .rect_filled(rect, 7.0, Color32::from_rgb(18, 21, 30));
    ui.painter().rect_stroke(
        rect,
        7.0,
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );

    let button_rect = |top: f32| {
        Rect::from_min_size(
            Pos2::new(rect.left() + 3.0, rect.top() + top),
            Vec2::new(28.0, 18.0),
        )
    };
    let paint_button = |ui: &egui::Ui, rect: Rect, id: &str, text: &str| {
        let response = ui.interact(rect, ui.scope_id().with(id), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(
                rect,
                4.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            );
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(13.0),
            if response.hovered() {
                palette.text
            } else {
                palette.text_muted
            },
        );
        response
    };
    let plus_response = paint_button(ui, button_rect(4.0), "zoom-plus", "+");
    ui.painter().text(
        Pos2::new(rect.center().x, rect.top() + 28.5),
        Align2::CENTER_CENTER,
        format!("{zoom_pct}%"),
        egui::FontId::proportional(9.0),
        palette.text,
    );
    let minus_response = paint_button(ui, button_rect(35.0), "zoom-minus", "−");
    let zoom_in = plus_response.clicked();
    let zoom_out = minus_response.clicked();
    plus_response.on_hover_text("Zoom In");
    minus_response.on_hover_text("Zoom Out");
    (zoom_in, zoom_out)
}

pub fn transport_button(
    ui: &mut egui::Ui,
    rect: Rect,
    icon: Icon,
    icon_size: f32,
    active: bool,
    tooltip: &str,
) -> Response {
    let palette = theme::palette();
    let response = ui.interact(rect, ui.make_persistent_id(tooltip), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            5.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 20),
        );
    }
    let color = if active {
        palette.accent
    } else if response.hovered() {
        Color32::WHITE
    } else {
        Color32::from_rgb(200, 208, 224)
    };
    paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(rect.center(), Vec2::splat(icon_size)),
        color,
    );
    response.on_hover_text(tooltip)
}

pub fn tab_button(ui: &mut egui::Ui, icon: Icon, label: &str, active: bool) -> Response {
    let palette = theme::palette();
    let width = ui.available_width().clamp(44.0, 52.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::click());
    ui.painter().rect_filled(
        rect,
        6.0,
        if active {
            palette.accent.gamma_multiply(0.1)
        } else if response.hovered() {
            palette.surface_hover
        } else {
            Color32::TRANSPARENT
        },
    );
    let color = if active {
        palette.accent
    } else {
        palette.text_muted
    };
    paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + 16.0),
            Vec2::splat(18.0),
        ),
        color,
    );
    ui.painter().text(
        Pos2::new(rect.center().x, rect.top() + 31.0),
        Align2::CENTER_TOP,
        label,
        egui::FontId::proportional(8.5),
        color,
    );
    response.on_hover_text(label.replace('\n', " "))
}

pub fn paint_icon(painter: &egui::Painter, icon: Icon, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let pt = |x: f32, y: f32| {
        Pos2::new(
            rect.left() + rect.width() * x,
            rect.top() + rect.height() * y,
        )
    };
    let polyline = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|(x, y)| pt(*x, *y)).collect(),
            stroke,
        ));
    };
    match icon {
        Icon::Back => {
            polyline(&[
                (0.45, 0.08),
                (0.23, 0.08),
                (0.08, 0.22),
                (0.08, 0.78),
                (0.23, 0.92),
                (0.45, 0.92),
            ]);
            polyline(&[(0.92, 0.5), (0.46, 0.5)]);
            polyline(&[(0.67, 0.29), (0.46, 0.5), (0.67, 0.71)]);
        }
        Icon::ArrowLeft => {
            polyline(&[(0.88, 0.5), (0.12, 0.5)]);
            polyline(&[(0.45, 0.16), (0.12, 0.5), (0.45, 0.84)]);
        }
        Icon::Mask => {
            painter.add(Shape::convex_polygon(
                [
                    pt(0.1, 0.5),
                    pt(0.12, 0.36),
                    pt(0.18, 0.25),
                    pt(0.25, 0.18),
                    pt(0.36, 0.12),
                    pt(0.5, 0.1),
                ]
                .to_vec(),
                color.gamma_multiply(0.7),
                Stroke::NONE,
            ));
            painter.rect_stroke(
                Rect::from_min_max(pt(0.1, 0.1), pt(0.9, 0.9)),
                3.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Grid => {
            painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
            for v in [1.0 / 3.0, 2.0 / 3.0] {
                polyline(&[(v, 0.0), (v, 1.0)]);
                polyline(&[(0.0, v), (1.0, v)]);
            }
        }
        Icon::Layers => {
            painter.add(Shape::convex_polygon(
                [pt(0.5, 0.08), pt(0.95, 0.32), pt(0.5, 0.56), pt(0.05, 0.32)].to_vec(),
                color,
                Stroke::NONE,
            ));
            polyline(&[(0.08, 0.53), (0.5, 0.77), (0.92, 0.53)]);
            polyline(&[(0.08, 0.72), (0.5, 0.96), (0.92, 0.72)]);
        }
        Icon::Blend => {
            polyline(&[
                (0.5, 0.08),
                (0.95, 0.32),
                (0.5, 0.56),
                (0.05, 0.32),
                (0.5, 0.08),
            ]);
            polyline(&[(0.08, 0.53), (0.5, 0.77), (0.92, 0.53)]);
        }
        Icon::Brand => {
            let points = (0..=48)
                .map(|index| {
                    let t = index as f32 / 48.0;
                    let angle = t * std::f32::consts::TAU * 1.6;
                    let radius = (0.08 + t * 0.38) * rect.width().min(rect.height());
                    Pos2::new(
                        rect.center().x + angle.cos() * radius,
                        rect.center().y + angle.sin() * radius,
                    )
                })
                .collect();
            painter.add(Shape::line(points, stroke));
        }
        Icon::Camera => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.06, 0.18), pt(0.66, 0.82)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            polyline(&[(0.68, 0.36), (0.96, 0.2), (0.96, 0.8), (0.68, 0.64)]);
        }
        Icon::CameraFilled => {
            painter.rect_filled(
                Rect::from_min_max(pt(0.08, 0.18), pt(0.68, 0.82)),
                2.0,
                color,
            );
            painter.add(Shape::convex_polygon(
                [pt(0.68, 0.36), pt(0.96, 0.2), pt(0.96, 0.8), pt(0.68, 0.64)].to_vec(),
                color,
                Stroke::NONE,
            ));
        }
        Icon::Undo | Icon::Redo => {
            if matches!(icon, Icon::Undo) {
                polyline(&[(0.42, 0.58), (0.14, 0.3), (0.42, 0.03)]);
                polyline(&[
                    (0.14, 0.3),
                    (0.73, 0.3),
                    (0.9, 0.38),
                    (0.98, 0.55),
                    (0.98, 0.72),
                    (0.9, 0.9),
                    (0.73, 0.98),
                    (0.45, 0.98),
                ]);
            } else {
                polyline(&[(0.58, 0.58), (0.86, 0.3), (0.58, 0.03)]);
                polyline(&[
                    (0.86, 0.3),
                    (0.27, 0.3),
                    (0.1, 0.38),
                    (0.02, 0.55),
                    (0.02, 0.72),
                    (0.1, 0.9),
                    (0.27, 0.98),
                    (0.55, 0.98),
                ]);
            }
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![pt(0.25, 0.17), pt(0.83, 0.5), pt(0.25, 0.83)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::PlayOutline => {
            painter.add(Shape::closed_line(
                [pt(0.2, 0.08), pt(0.88, 0.5), pt(0.2, 0.92)].to_vec(),
                stroke,
            ));
        }
        Icon::Pause => {
            painter.rect_filled(
                Rect::from_min_max(pt(0.2, 0.12), pt(0.42, 0.88)),
                1.0,
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(pt(0.58, 0.12), pt(0.8, 0.88)),
                1.0,
                color,
            );
        }
        Icon::Loop => {
            polyline(&[
                (0.82, 0.28),
                (0.68, 0.12),
                (0.28, 0.12),
                (0.12, 0.3),
                (0.12, 0.48),
            ]);
            polyline(&[
                (0.18, 0.72),
                (0.32, 0.88),
                (0.72, 0.88),
                (0.88, 0.7),
                (0.88, 0.52),
            ]);
            polyline(&[(0.7, 0.16), (0.84, 0.28), (0.7, 0.4)]);
            polyline(&[(0.3, 0.6), (0.16, 0.72), (0.3, 0.84)]);
        }
        Icon::Start | Icon::End => {
            if matches!(icon, Icon::Start) {
                painter.rect_filled(
                    Rect::from_min_max(pt(0.17, 0.21), pt(0.27, 0.79)),
                    0.0,
                    color,
                );
                painter.add(Shape::convex_polygon(
                    [pt(0.83, 0.21), pt(0.38, 0.5), pt(0.83, 0.79)].to_vec(),
                    color,
                    Stroke::NONE,
                ));
            } else {
                painter.rect_filled(
                    Rect::from_min_max(pt(0.73, 0.21), pt(0.83, 0.79)),
                    0.0,
                    color,
                );
                painter.add(Shape::convex_polygon(
                    [pt(0.17, 0.21), pt(0.63, 0.5), pt(0.17, 0.79)].to_vec(),
                    color,
                    Stroke::NONE,
                ));
            }
        }
        Icon::Bookmark => {
            painter.add(Shape::closed_line(
                [
                    pt(0.2, 0.08),
                    pt(0.8, 0.08),
                    pt(0.8, 0.94),
                    pt(0.5, 0.72),
                    pt(0.2, 0.94),
                ]
                .to_vec(),
                stroke,
            ));
        }
        Icon::Keyframe => {
            painter.add(Shape::closed_line(
                [pt(0.5, 0.06), pt(0.94, 0.5), pt(0.5, 0.94), pt(0.06, 0.5)].to_vec(),
                stroke,
            ));
            painter.circle_filled(rect.center(), rect.width() * 0.09, color);
        }
        Icon::Curve => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.1, 0.12), pt(0.9, 0.88)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            polyline(&[(0.5, 0.12), (0.5, 0.88)]);
        }
        Icon::Speed => {
            let radius = rect.width() * 0.4;
            let arc = (0..=12)
                .map(|index| {
                    let angle = std::f32::consts::PI + index as f32 * std::f32::consts::PI / 12.0;
                    Pos2::new(
                        rect.center().x + angle.cos() * radius,
                        rect.center().y + angle.sin() * radius,
                    )
                })
                .collect();
            painter.add(Shape::line(arc, stroke));
            polyline(&[(0.5, 0.5), (0.76, 0.27)]);
            painter.circle_filled(rect.center(), rect.width() * 0.07, color);
        }
        Icon::Transform => {
            polyline(&[(0.5, 0.08), (0.58, 0.16), (0.42, 0.16), (0.5, 0.08)]);
            polyline(&[(0.5, 0.92), (0.58, 0.84), (0.42, 0.84), (0.5, 0.92)]);
            polyline(&[(0.08, 0.5), (0.16, 0.42), (0.16, 0.58), (0.08, 0.5)]);
            polyline(&[(0.92, 0.5), (0.84, 0.42), (0.84, 0.58), (0.92, 0.5)]);
            let arc = (0..=18)
                .map(|index| {
                    let angle = 2.6 - 5.08 * index as f32 / 18.0;
                    Pos2::new(
                        rect.center().x + angle.cos() * rect.width() * 0.25,
                        rect.center().y + angle.sin() * rect.height() * 0.25,
                    )
                })
                .collect();
            painter.add(Shape::line(arc, stroke));
        }
        Icon::Effects => {
            for index in 0..8 {
                let angle = index as f32 * std::f32::consts::FRAC_PI_4;
                let start = Pos2::new(
                    rect.center().x + angle.cos() * rect.width() * 0.18,
                    rect.center().y + angle.sin() * rect.height() * 0.18,
                );
                let end = Pos2::new(
                    rect.center().x + angle.cos() * rect.width() * 0.44,
                    rect.center().y + angle.sin() * rect.height() * 0.44,
                );
                painter.line_segment([start, end], stroke);
            }
        }
        Icon::TrimLeft => {
            polyline(&[(0.62, 0.1), (0.62, 0.9)]);
            painter.rect_stroke(
                Rect::from_min_max(pt(0.38, 0.3), pt(0.62, 0.7)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            for y in [0.3, 0.7] {
                for x in [0.08, 0.19, 0.3] {
                    painter.line_segment([pt(x, y), pt(x + 0.06, y)], stroke);
                }
            }
        }
        Icon::Split => {
            polyline(&[(0.5, 0.08), (0.5, 0.92)]);
            painter.rect_stroke(
                Rect::from_min_max(pt(0.06, 0.25), pt(0.42, 0.75)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(pt(0.58, 0.25), pt(0.94, 0.75)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Icon::TrimRight => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.12, 0.3), pt(0.42, 0.7)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            polyline(&[(0.78, 0.1), (0.78, 0.9)]);
            polyline(&[(0.42, 0.5), (0.74, 0.5)]);
            polyline(&[(0.58, 0.35), (0.74, 0.5), (0.58, 0.65)]);
        }
        Icon::Audio => {
            polyline(&[
                (0.46, 0.21),
                (0.25, 0.38),
                (0.08, 0.38),
                (0.08, 0.63),
                (0.25, 0.63),
                (0.46, 0.79),
                (0.46, 0.21),
            ]);
            let arc = |start: f32, end: f32, radius: f32| {
                (0..=12)
                    .map(|index| {
                        let angle = start + (end - start) * index as f32 / 12.0;
                        Pos2::new(
                            rect.center().x + angle.cos() * rect.width() * radius,
                            rect.center().y + angle.sin() * rect.height() * radius,
                        )
                    })
                    .collect::<Vec<_>>()
            };
            painter.add(Shape::line(arc(-0.74, 0.74, 0.36), stroke));
            painter.add(Shape::line(arc(-0.95, 0.95, 0.48), stroke));
        }
        Icon::Close => {
            polyline(&[(0.22, 0.22), (0.78, 0.78)]);
            polyline(&[(0.78, 0.22), (0.22, 0.78)]);
        }
        Icon::Settings => {
            let points = (0..=40)
                .map(|index| {
                    let segment = index % 5;
                    let radius = if segment == 2 || segment == 3 {
                        0.49
                    } else {
                        0.4
                    };
                    let angle =
                        -std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::TAU / 40.0;
                    Pos2::new(
                        rect.center().x + angle.cos() * rect.width() * radius,
                        rect.center().y + angle.sin() * rect.height() * radius,
                    )
                })
                .collect::<Vec<_>>();
            painter.add(Shape::closed_line(points, stroke));
            painter.circle_stroke(rect.center(), rect.width() * 0.14, stroke);
        }
        Icon::Export => {
            polyline(&[(0.48, 0.12), (0.88, 0.12), (0.88, 0.52)]);
            polyline(&[(0.86, 0.14), (0.43, 0.57)]);
            polyline(&[
                (0.68, 0.56),
                (0.68, 0.86),
                (0.12, 0.86),
                (0.12, 0.28),
                (0.43, 0.28),
            ]);
        }
        Icon::Drawing | Icon::Pencil | Icon::Brush => {
            polyline(&[
                (0.18, 0.82),
                (0.72, 0.18),
                (0.86, 0.32),
                (0.3, 0.86),
                (0.18, 0.82),
            ]);
            polyline(&[(0.18, 0.82), (0.12, 0.94), (0.3, 0.86)]);
        }
        Icon::Search => {
            painter.circle_stroke(
                Pos2::new(rect.center().x - 1.5, rect.center().y - 1.5),
                rect.width() * 0.31,
                stroke,
            );
            polyline(&[(0.66, 0.66), (0.96, 0.96)]);
        }
        Icon::Eye => {
            let points = (0..=20)
                .map(|index| {
                    let angle = std::f32::consts::PI * 2.0 * index as f32 / 20.0;
                    Pos2::new(
                        rect.center().x + angle.cos() * rect.width() * 0.47,
                        rect.center().y + angle.sin() * rect.height() * 0.31,
                    )
                })
                .collect::<Vec<_>>();
            painter.add(Shape::closed_line(points, stroke));
            painter.circle_stroke(rect.center(), rect.width() * 0.16, stroke);
        }
        Icon::Delete => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.25, 0.3), pt(0.75, 0.92)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            polyline(&[(0.15, 0.2), (0.85, 0.2)]);
            polyline(&[(0.38, 0.1), (0.62, 0.1)]);
            polyline(&[(0.42, 0.42), (0.42, 0.78)]);
            polyline(&[(0.58, 0.42), (0.58, 0.78)]);
        }
        Icon::Duplicate => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.28, 0.08), pt(0.88, 0.7)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(pt(0.08, 0.3), pt(0.68, 0.92)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Eraser => {
            painter.add(Shape::closed_line(
                [
                    pt(0.12, 0.62),
                    pt(0.58, 0.12),
                    pt(0.92, 0.42),
                    pt(0.46, 0.92),
                ]
                .to_vec(),
                stroke,
            ));
            polyline(&[(0.36, 0.36), (0.7, 0.66)]);
        }
        Icon::Circle => {
            painter.circle_stroke(rect.center(), rect.width() * 0.4, stroke);
        }
        Icon::ColorFill => {
            painter.add(Shape::closed_line(
                [
                    pt(0.79, 0.46),
                    pt(0.46, 0.13),
                    pt(0.1, 0.49),
                    pt(0.1, 0.61),
                    pt(0.32, 0.83),
                    pt(0.43, 0.83),
                ]
                .to_vec(),
                stroke,
            ));
            polyline(&[(0.21, 0.08), (0.42, 0.29)]);
            polyline(&[(0.08, 0.54), (0.71, 0.54)]);
            painter.add(Shape::closed_line(
                [
                    pt(0.83, 0.69),
                    pt(0.92, 0.82),
                    pt(0.92, 0.85),
                    pt(0.83, 0.94),
                    pt(0.75, 0.85),
                    pt(0.75, 0.82),
                ]
                .to_vec(),
                stroke,
            ));
        }
        Icon::Square => {
            painter.rect_stroke(rect.shrink(2.0), 2.0, stroke, egui::StrokeKind::Inside);
        }
        Icon::BorderShadow => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.16, 0.16), pt(0.75, 0.75)),
                3.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(pt(0.29, 0.29), pt(0.63, 0.63)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            polyline(&[(0.33, 0.88), (0.75, 0.88), (0.88, 0.75), (0.88, 0.33)]);
        }
        Icon::Triangle => {
            painter.add(Shape::closed_line(
                [pt(0.5, 0.08), pt(0.94, 0.9), pt(0.06, 0.9)].to_vec(),
                stroke,
            ));
        }
        Icon::Star => {
            let points = (0..10)
                .map(|index| {
                    let angle =
                        -std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::PI / 5.0;
                    let radius = if index % 2 == 0 { 0.48 } else { 0.22 };
                    Pos2::new(
                        rect.center().x + angle.cos() * rect.width() * radius,
                        rect.center().y + angle.sin() * rect.height() * radius,
                    )
                })
                .collect::<Vec<_>>();
            painter.add(Shape::closed_line(points, stroke));
        }
        Icon::EditShape => {
            painter.circle_stroke(pt(0.29, 0.29), rect.width() * 0.125, stroke);
            painter.add(Shape::closed_line(
                [pt(0.71, 0.17), pt(0.88, 0.42), pt(0.54, 0.42)].to_vec(),
                stroke,
            ));
            painter.rect_stroke(
                Rect::from_min_max(pt(0.17, 0.58), pt(0.42, 0.83)),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.add(Shape::closed_line(
                [
                    pt(0.71, 0.58),
                    pt(0.81, 0.69),
                    pt(0.71, 0.79),
                    pt(0.6, 0.69),
                ]
                .to_vec(),
                stroke,
            ));
        }
        Icon::Pie => {
            let mut points = vec![pt(0.5, 0.5)];
            points.extend((0..=7).map(|index| {
                let angle =
                    -std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::FRAC_PI_4;
                pt(0.5 + angle.cos() * 0.45, 0.5 + angle.sin() * 0.45)
            }));
            painter.add(Shape::closed_line(points, stroke));
        }
        Icon::Hexagon | Icon::Polygon => {
            let sides = if matches!(icon, Icon::Hexagon) { 6 } else { 7 };
            let points = (0..sides)
                .map(|index| {
                    let angle = -std::f32::consts::FRAC_PI_2
                        + index as f32 * std::f32::consts::TAU / sides as f32;
                    pt(0.5 + angle.cos() * 0.45, 0.5 + angle.sin() * 0.45)
                })
                .collect::<Vec<_>>();
            painter.add(Shape::closed_line(points, stroke));
        }
        Icon::Cross => {
            painter.add(Shape::closed_line(
                [
                    pt(0.35, 0.05),
                    pt(0.65, 0.05),
                    pt(0.65, 0.35),
                    pt(0.95, 0.35),
                    pt(0.95, 0.65),
                    pt(0.65, 0.65),
                    pt(0.65, 0.95),
                    pt(0.35, 0.95),
                    pt(0.35, 0.65),
                    pt(0.05, 0.65),
                    pt(0.05, 0.35),
                    pt(0.35, 0.35),
                ]
                .to_vec(),
                stroke,
            ));
        }
        Icon::Arrow => {
            painter.add(Shape::closed_line(
                [
                    pt(0.04, 0.38),
                    pt(0.62, 0.38),
                    pt(0.62, 0.12),
                    pt(0.96, 0.5),
                    pt(0.62, 0.88),
                    pt(0.62, 0.62),
                    pt(0.04, 0.62),
                ]
                .to_vec(),
                stroke,
            ));
        }
        Icon::Text => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "T",
                egui::FontId::proportional(rect.height()),
                color,
            );
        }
        Icon::Group => {
            painter.rect_stroke(rect.shrink(1.0), 2.0, stroke, egui::StrokeKind::Inside);
            polyline(&[(0.5, 0.05), (0.5, 0.95)]);
            polyline(&[(0.05, 0.5), (0.95, 0.5)]);
        }
        Icon::Null => {
            painter.circle_stroke(rect.center(), rect.width() * 0.38, stroke);
            polyline(&[(0.12, 0.12), (0.88, 0.88)]);
            polyline(&[(0.88, 0.12), (0.12, 0.88)]);
        }
    }
}

pub fn toggle(ui: &mut egui::Ui, label: &str, value: &mut bool) -> Response {
    let palette = theme::palette();
    let response = ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(42.0, 23.0), Sense::click());
            ui.painter().rect_filled(
                rect,
                12.0,
                if *value {
                    palette.toggle_on
                } else {
                    palette.surface_hover
                },
            );
            let knob_x = if *value {
                rect.right() - 11.5
            } else {
                rect.left() + 11.5
            };
            ui.painter()
                .circle_filled(Pos2::new(knob_x, rect.center().y), 9.0, palette.header);
            if response.clicked() {
                *value = !*value;
            }
            response
        })
        .inner
    });
    response.inner
}

pub fn tick_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    decimals: usize,
) -> bool {
    let palette = theme::palette();
    let min = *range.start();
    let max = *range.end();
    let old = *value;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.monospace(format!("{value:.decimals$}"));
        });
    });
    let width = ui.available_width().max(48.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click_and_drag());
    let center_y = rect.center().y;
    let track = Rect::from_min_max(
        Pos2::new(rect.left(), center_y - 1.0),
        Pos2::new(rect.right(), center_y + 1.0),
    );
    ui.painter().rect_filled(track, 1.0, palette.border);
    for index in 0..=(width / 4.0).floor() as usize {
        let x = rect.left() + index as f32 * 4.0;
        if x > rect.right() {
            break;
        }
        ui.painter().line_segment(
            [Pos2::new(x, center_y - 7.0), Pos2::new(x, center_y + 7.0)],
            Stroke::new(1.0, Color32::from_white_alpha(26)),
        );
    }
    let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
    let x = rect.left() + rect.width() * t;
    ui.painter().line_segment(
        [Pos2::new(rect.left(), center_y), Pos2::new(x, center_y)],
        Stroke::new(2.0, palette.accent),
    );
    ui.painter().line_segment(
        [
            Pos2::new(x, rect.top() + 1.0),
            Pos2::new(x, rect.bottom() - 1.0),
        ],
        Stroke::new(2.5, palette.accent),
    );
    if response.dragged() || response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            *value = min + ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0) * (max - min);
        }
    }
    (*value - old).abs() > f32::EPSILON
}

pub fn section_title(ui: &mut egui::Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .size(11.0)
            .color(theme::palette().text_muted),
    );
}

pub fn surface_button(ui: &mut egui::Ui, label: &str, selected: bool) -> Response {
    let palette = theme::palette();
    ui.add(
        egui::Button::new(label)
            .fill(if selected {
                palette.accent.gamma_multiply(0.18)
            } else {
                palette.surface
            })
            .stroke(if selected {
                Stroke::new(1.0, palette.accent)
            } else {
                Stroke::NONE
            })
            .corner_radius(6),
    )
}

#[allow(dead_code)]
pub fn text_color() -> Color32 {
    theme::palette().text
}
