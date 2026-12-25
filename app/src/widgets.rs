use crate::theme;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Back,
    ArrowLeft,
    Mask,
    Grid,
    Layers,
    Media,
    Template,
    Brand,
    Spiral,
    Camera,
    CameraFilled,
    CameraOff,
    Preview(bool),
    Aperture,
    ViewAngle,
    Fog,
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
    Position,
    Rotation,
    Scale,
    Skew,
    More,
    AspectLock,
    Effects,
    TrimLeft,
    Split,
    TrimRight,
    Audio,
    Music,
    Movie,
    Close,
    Settings,
    Export,
    Save,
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
    Hexagon,
    Polygon,
    Text,
    Group,
    Null,
    Parent,
    ColorFill,
    BorderShadow,
    Blend,
    EditShape,
    Multi,
    GroupBox(crate::state::GroupMode),
    Align(crate::state::LayerAlignment),
    Timing(crate::state::MultiTimingAction),
    Next(bool),
    Extend(bool),
    Cut(bool),
    Grip,
    Smudge,
    Diamond,
    Rounded,
}

pub fn icon_button(ui: &mut egui::Ui, icon: Icon, active: bool, tooltip: &str) -> Response {
    let palette = theme::palette();
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    let bg = if active {
        palette.accent.gamma_multiply(0.1)
    } else if response.hovered() {
        palette.surface_hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 7.0, bg);
    paint_icon(
        ui.painter(),
        icon,
        rect.shrink(8.0),
        if !enabled {
            palette.text_dim
        } else if active {
            palette.accent
        } else {
            palette.text_muted
        },
    );
    response.on_hover_text(tooltip)
}

pub fn header_button(ui: &mut egui::Ui, icon: Icon, tip: &str, width: f32) -> Response {
    let p = theme::palette();
    let (rect, r) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(
            rect,
            6.0,
            p.ink.gamma_multiply(if r.is_pointer_button_down_on() {
                0.22
            } else {
                0.11
            }),
        );
    }
    paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(rect.center(), Vec2::splat(16.0_f32.min(width - 2.0))),
        p.ink,
    );
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

pub fn badge(painter: &egui::Painter, center: Pos2, label: &str) {
    let p = theme::palette();
    let rect = Rect::from_center_size(center, Vec2::new(25.0, 12.0));
    painter.rect_filled(
        rect,
        4.0,
        if label == "TRY" {
            p.badge_try
        } else {
            p.badge_new_bg
        },
    );
    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        theme::font_extrabold(8.0),
        p.ink,
    );
}

pub fn zoom_pill(ui: &mut egui::Ui, zoom_pct: u16) -> (bool, bool) {
    let palette = theme::palette();
    let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 65.0), Sense::hover());
    let rect = outer_rect.shrink2(Vec2::new(0.0, 4.0));
    ui.painter().rect_filled(rect, 7.0, palette.canvas);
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
            ui.painter().rect_filled(rect, 4.0, palette.surface_hover);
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
        ui.painter().rect_filled(rect, 5.0, palette.surface_hover);
    }
    let color = if active {
        palette.accent
    } else if response.hovered() {
        palette.text
    } else {
        palette.text_muted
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
    let stroke = Stroke::new((rect.width() * 0.082).clamp(0.9, 1.55), color);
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
        Icon::ViewAngle => {
            polyline(&[(0.96, 0.06), (0.065, 0.5), (0.96, 0.94)]);
            for i in 0..3 {
                let y = 0.39 + i as f32 * 0.11;
                painter.line_segment(
                    [pt(0.39, y), pt(0.96, y)],
                    Stroke::new(0.8, color.gamma_multiply(0.7)),
                );
            }
        }
        Icon::Aperture => {
            let center = rect.center();
            let r = rect.width() * 0.47;
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::TAU / 6.;
                let mut points = vec![center + Vec2::angled(a + 1.25) * (r * 0.34)];
                for j in 0..=4 {
                    points.push(center + Vec2::angled(a + j as f32 * 0.23) * r);
                }
                points.push(center + Vec2::angled(a + 2.16) * (r * 0.34));
                painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
            }
        }
        Icon::Fog => {
            painter.circle_filled(pt(0.5, 0.45), rect.width() * 0.32, color);
            for (y, h) in [(0.64, 0.49), (0.79, 0.4), (0.93, 0.27)] {
                polyline(&[(0.5 - h, y), (0.5 + h, y)]);
            }
        }
        Icon::Media => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.06, 0.16), pt(0.83, 0.8)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            polyline(&[
                (0.15, 0.67),
                (0.36, 0.46),
                (0.5, 0.61),
                (0.62, 0.49),
                (0.76, 0.66),
            ]);
            polyline(&[(0.22, 0.9), (0.93, 0.9), (0.93, 0.29)]);
            painter.circle_filled(pt(0.6, 0.34), rect.width() * 0.066, color);
        }
        Icon::Template => {
            painter.rect_stroke(rect.shrink(2.), 3., stroke, egui::StrokeKind::Inside);
            polyline(&[(0.11, 0.36), (0.89, 0.36)]);
            polyline(&[(0.45, 0.36), (0.45, 0.87)]);
        }
        Icon::Parent => {
            painter.circle_stroke(pt(0.26, 0.26), rect.width() * 0.17, stroke);
            painter.circle_stroke(pt(0.75, 0.74), rect.width() * 0.17, stroke);
            polyline(&[(0.26, 0.43), (0.26, 0.74), (0.58, 0.74)]);
            polyline(&[(0.5, 0.26), (0.75, 0.26), (0.75, 0.48)]);
        }
        Icon::Grip => {
            for y in [0.25, 0.5, 0.75] {
                polyline(&[(0.12, y), (0.88, y)]);
            }
        }
        Icon::Next(right) => {
            let x = if right { 0.3 } else { 0.7 };
            painter.add(Shape::convex_polygon(
                vec![pt(x, 0.18), pt(1.0 - x, 0.5), pt(x, 0.82)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Multi | Icon::Rounded => {
            painter.rect_stroke(rect.shrink(1.5), 3.0, stroke, egui::StrokeKind::Inside);
            if matches!(icon, Icon::Multi) {
                polyline(&[(0.29, 0.5), (0.44, 0.66), (0.72, 0.34)]);
            }
        }
        Icon::Smudge => {
            for (x, y) in [(0.05, 0.75), (0.22, 0.49), (0.38, 0.23)] {
                polyline(&[
                    (x, y),
                    (x + 0.19, y - 0.1),
                    (x + 0.36, y + 0.03),
                    (x + 0.55, y - 0.06),
                ]);
            }
        }

        Icon::Diamond => polyline(&[
            (0.5, 0.03),
            (0.94, 0.5),
            (0.5, 0.97),
            (0.06, 0.5),
            (0.5, 0.03),
        ]),
        Icon::GroupBox(mode) => {
            for i in 0..4 {
                let a = 0.05 + i as f32 * 0.26;
                for b in [0.04, 0.96] {
                    polyline(&[(a, b), (a + 0.105, b)]);
                    polyline(&[(b, a), (b, a + 0.105)]);
                }
            }
            use crate::state::GroupMode::*;
            match mode {
                Normal => {
                    painter.rect_filled(
                        Rect::from_min_max(pt(0.24, 0.25), pt(0.57, 0.58)),
                        1.0,
                        color,
                    );
                    painter.circle_stroke(pt(0.61, 0.61), rect.width() * 0.17, stroke);
                }
                Mask => {
                    painter.circle_filled(rect.center(), rect.width() * 0.25, color);
                }
                Exclude => {
                    painter.circle_stroke(rect.center(), rect.width() * 0.25, stroke);
                    polyline(&[(0.3, 0.7), (0.7, 0.3)]);
                }
            }
        }
        Icon::Align(a) => {
            use crate::state::LayerAlignment::*;
            let vertical = matches!(a, Top | Bottom | CenterV | DistributeV);
            let point = |x, y| if vertical { pt(y, x) } else { pt(x, y) };
            let center = matches!(a, CenterH | CenterV);
            let dist = matches!(a, DistributeH | DistributeV);
            let edge = if center {
                0.5
            } else if matches!(a, Right | Bottom) {
                0.88
            } else {
                0.12
            };
            painter.line_segment([point(edge, 0.08), point(edge, 0.92)], stroke);
            if dist {
                painter.line_segment([point(0.88, 0.08), point(0.88, 0.92)], stroke);
            }
            let half = if dist { 0.10 } else { 0.22 };
            let mid = if dist || center {
                0.5
            } else {
                1.0 - edge * 0.32 - 0.34
            };
            painter.rect_stroke(
                Rect::from_two_pos(point(mid - half, 0.29), point(mid + half, 0.71)),
                0.0,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        Icon::Timing(action) => {
            use crate::state::MultiTimingAction::*;
            match action {
                Sequence | AlignStart | AlignEnd => {
                    for i in 0..3 {
                        let y = 0.12 + i as f32 * 0.30;
                        let w = if action == Sequence {
                            0.34
                        } else {
                            0.79 - i as f32 * 0.17
                        };
                        let x = match action {
                            Sequence => 0.05 + i as f32 * 0.28,
                            AlignEnd => 0.91 - w,
                            _ => 0.09,
                        };
                        painter.rect_filled(
                            Rect::from_min_max(pt(x, y), pt(x + w, y + 0.16)),
                            1.0,
                            color,
                        );
                    }
                }
                MoveToPlayhead | TrimToPlayhead => {
                    let f = |x: f32| if action == MoveToPlayhead { 1.0 - x } else { x };
                    polyline(&[(f(0.89), 0.08), (f(0.89), 0.92)]);
                    polyline(&[(f(0.07), 0.5), (f(0.66), 0.5)]);
                    polyline(&[(f(0.43), 0.24), (f(0.69), 0.5), (f(0.43), 0.76)]);
                }
            }
        }
        Icon::Extend(left) | Icon::Cut(left) => {
            let f = |x: f32| if left { x } else { 1.0 - x };
            polyline(&[(f(0.16), 0.09), (f(0.16), 0.91)]);
            if matches!(icon, Icon::Extend(_)) {
                polyline(&[(f(0.9), 0.5), (f(0.32), 0.5)]);
                polyline(&[(f(0.52), 0.26), (f(0.31), 0.5), (f(0.52), 0.74)]);
            } else {
                painter.rect_filled(
                    Rect::from_two_pos(pt(f(0.32), 0.29), pt(f(0.89), 0.71)),
                    1.0,
                    color,
                );
            }
        }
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
                vec![
                    pt(0.19, 0.81),
                    pt(0.19, 0.31),
                    pt(0.34, 0.34),
                    pt(0.48, 0.41),
                    pt(0.59, 0.52),
                    pt(0.66, 0.66),
                    pt(0.69, 0.81),
                ],
                color,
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
            let ctx = painter.ctx();
            let id = egui::Id::unique("exoalight-launcher");
            let texture = ctx
                .data(|data| data.get_temp::<egui::TextureHandle>(id))
                .unwrap_or_else(|| {
                    let icon = launcher_icon();
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [icon.width as usize, icon.height as usize],
                        &icon.rgba,
                    );
                    let handle = ctx.load_texture("exoalight", image, egui::TextureOptions::LINEAR);
                    ctx.data_mut(|data| data.insert_temp(id, handle.clone()));
                    handle
                });
            painter.image(
                texture.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                Color32::WHITE,
            );
        }
        Icon::Spiral => {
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
        Icon::Preview(open) => {
            for x in [0.08, 0.92] {
                for y in [0.18, 0.98] {
                    let dx = if x < 0.5 { 0.15 } else { -0.15 };
                    let dy = if y < 0.5 { 0.15 } else { -0.15 };
                    polyline(&[(x + dx, y), (x, y), (x, y + dy)]);
                }
            }
            painter.rect_stroke(
                Rect::from_min_max(pt(0.22, 0.34), pt(0.78, 0.82)),
                1.,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.add(Shape::convex_polygon(
                if open {
                    vec![pt(0.39, -0.12), pt(0.5, 0.05), pt(0.61, -0.12)]
                } else {
                    vec![pt(0.39, 0.05), pt(0.5, -0.12), pt(0.61, 0.05)]
                },
                color,
                Stroke::NONE,
            ));
        }
        Icon::CameraFilled | Icon::CameraOff => {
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
            if matches!(icon, Icon::CameraOff) {
                let slash = [pt(0.2, 0.1), pt(0.81, 0.9)];
                painter.line_segment(
                    slash,
                    Stroke::new(stroke.width * 2.4, theme::palette().surface_hover),
                );
                painter.line_segment(slash, stroke);
            }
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
                3.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            polyline(&[
                (0.16, 0.82),
                (0.29, 0.80),
                (0.39, 0.73),
                (0.48, 0.59),
                (0.55, 0.41),
                (0.63, 0.27),
                (0.74, 0.20),
                (0.85, 0.18),
            ]);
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
        Icon::Position => {
            polyline(&[(0.5, 0.08), (0.5, 0.92)]);
            polyline(&[(0.08, 0.5), (0.92, 0.5)]);
            polyline(&[(0.5, 0.08), (0.38, 0.21)]);
            polyline(&[(0.5, 0.08), (0.62, 0.21)]);
            polyline(&[(0.5, 0.92), (0.38, 0.79)]);
            polyline(&[(0.5, 0.92), (0.62, 0.79)]);
            polyline(&[(0.08, 0.5), (0.21, 0.38)]);
            polyline(&[(0.08, 0.5), (0.21, 0.62)]);
            polyline(&[(0.92, 0.5), (0.79, 0.38)]);
            polyline(&[(0.92, 0.5), (0.79, 0.62)]);
        }
        Icon::Rotation => {
            let arc = (0..=24)
                .map(|index| {
                    let angle =
                        -std::f32::consts::FRAC_PI_4 + index as f32 * std::f32::consts::TAU / 24.0;
                    Pos2::new(
                        rect.center().x + angle.cos() * rect.width() * 0.37,
                        rect.center().y + angle.sin() * rect.height() * 0.37,
                    )
                })
                .collect();
            painter.add(Shape::line(arc, stroke));
            polyline(&[(0.7, 0.11), (0.91, 0.17), (0.84, 0.39)]);
            painter.rect_stroke(
                Rect::from_min_max(pt(0.38, 0.38), pt(0.62, 0.62)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Scale => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.18, 0.18), pt(0.82, 0.82)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            polyline(&[(0.5, 0.5), (0.88, 0.12)]);
            polyline(&[(0.67, 0.12), (0.88, 0.12), (0.88, 0.33)]);
            polyline(&[(0.5, 0.5), (0.12, 0.88)]);
            polyline(&[(0.12, 0.67), (0.12, 0.88), (0.33, 0.88)]);
        }
        Icon::Skew => {
            painter.add(Shape::closed_line(
                [
                    pt(0.25, 0.18),
                    pt(0.88, 0.18),
                    pt(0.75, 0.82),
                    pt(0.12, 0.82),
                ]
                .to_vec(),
                stroke,
            ));
            polyline(&[(0.56, 0.18), (0.44, 0.82)]);
        }
        Icon::More => {
            for x in [0.2, 0.5, 0.8] {
                painter.circle_filled(pt(x, 0.5), rect.width() * 0.08, color);
            }
        }
        Icon::AspectLock => {
            painter.circle_stroke(pt(0.37, 0.57), rect.width() * 0.22, stroke);
            painter.circle_stroke(pt(0.63, 0.43), rect.width() * 0.22, stroke);
            polyline(&[(0.35, 0.65), (0.65, 0.35)]);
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
        Icon::Music => {
            polyline(&[(0.37, 0.77), (0.37, 0.21), (0.87, 0.06), (0.87, 0.63)]);
            polyline(&[(0.37, 0.39), (0.87, 0.24)]);
            for (x, y) in [(0.235, 0.79), (0.735, 0.65)] {
                painter.circle_stroke(pt(x, y), rect.width() * 0.135, stroke);
            }
        }
        Icon::Movie => {
            painter.rect_stroke(
                rect.shrink(rect.width() * 0.045),
                rect.width() * 0.1,
                stroke,
                egui::StrokeKind::Inside,
            );
            for y in [0.27, 0.73] {
                polyline(&[(0.06, y), (0.94, y)]);
            }
            for x in [0.34, 0.66] {
                polyline(&[(x, 0.07), (x, 0.27)]);
                polyline(&[(x, 0.73), (x, 0.93)]);
            }
            painter.add(Shape::convex_polygon(
                vec![pt(0.44, 0.36), pt(0.66, 0.5), pt(0.44, 0.64)],
                color,
                Stroke::NONE,
            ));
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
        Icon::Save => {
            polyline(&[(0.5, 0.08), (0.5, 0.64)]);
            polyline(&[(0.28, 0.43), (0.5, 0.65), (0.72, 0.43)]);
            polyline(&[(0.08, 0.58), (0.08, 0.88), (0.92, 0.88), (0.92, 0.58)]);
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

pub fn swatches(ui: &mut egui::Ui, origin: Pos2, size: f32, color: &mut Color32) {
    const RGB: [u32; 14] = [
        0xff4444, 0xf5a623, 0xffee58, 0x22d636, 0x17e1e1, 0x3857ff, 0xc744e8, 0xffffff, 0xc4c4c4,
        0x8a8a8a, 0x4a4a4a, 0x000000, 0x64b5e6, 0x8fc992,
    ];
    let current = color.to_srgba_unmultiplied();
    for (index, rgb) in RGB.into_iter().enumerate() {
        let [_, r, g, b] = rgb.to_be_bytes();
        let offset = Vec2::new((index % 7) as f32, (index / 7) as f32) * (size + 4.);
        let rect = Rect::from_min_size(origin + offset, Vec2::splat(size));
        let response = ui.interact(
            rect,
            ui.make_persistent_id(("swatch", index)),
            Sense::click(),
        );
        ui.painter()
            .rect_filled(rect, 4., Color32::from_rgb(r, g, b));
        let selected = current[..3] == [r, g, b];
        let edge = if selected || response.hovered() {
            theme::palette().text
        } else {
            Color32::from_white_alpha(32)
        };
        ui.painter().rect_stroke(
            rect,
            4.,
            Stroke::new(if selected { 2. } else { 1. }, edge),
            egui::StrokeKind::Inside,
        );
        if response.clicked() {
            *color = Color32::from_rgba_unmultiplied(r, g, b, current[3]);
        }
    }
}

pub fn scale_labels(ui: &mut egui::Ui, labels: [&str; 3]) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.), Sense::hover());
    for ((pos, align), label) in [
        (r.left_center(), Align2::LEFT_CENTER),
        (r.center(), Align2::CENTER_CENTER),
        (r.right_center(), Align2::RIGHT_CENTER),
    ]
    .into_iter()
    .zip(labels)
    {
        ui.painter().text(
            pos,
            align,
            label,
            theme::font_medium(10.),
            theme::palette().text_muted,
        );
    }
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
            Stroke::new(1.0, palette.text.gamma_multiply(0.15)),
        );
    }
    let t = ((*value - min) / (max - min).max(f32::EPSILON)).clamp(0.0, 1.0);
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

pub(crate) fn launcher_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/brand/window.png"))
        .expect("valid embedded ExoAlight icon")
}
