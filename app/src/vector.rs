//! Editable contours use layer-local UV coordinates. Only geometry and its
//! keys belong to a project. Cursor, point selection and drags are transient.
use crate::{
    state::{EditorState, InspectorTab, Layer, LayerKind},
    theme,
    widgets::{self, Icon},
};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Contour {
    pub points: Vec<[f32; 2]>,
    #[serde(default)]
    pub smooth: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PathKey {
    pub time_sec: f32,
    contours: Vec<Contour>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Path {
    pub contours: Vec<Contour>,
    #[serde(default)]
    pub keys: Vec<PathKey>,
}

impl Path {
    pub fn sample(&mut self, time: f32) {
        if self.keys.is_empty() {
            return;
        }
        let next = self.keys.partition_point(|k| k.time_sec <= time);
        let a = &self.keys[next.saturating_sub(1)];
        self.contours.clone_from(&a.contours);
        let Some(b) = self.keys.get(next) else {
            return;
        };
        // Hold the earlier outline across topology changes.
        if b.time_sec <= a.time_sec
            || a.contours.len() != b.contours.len()
            || a.contours
                .iter()
                .zip(&b.contours)
                .any(|(x, y)| x.points.len() != y.points.len())
        {
            return;
        }
        let t = ((time - a.time_sec) / (b.time_sec - a.time_sec)).clamp(0., 1.);
        for (from, to) in self.contours.iter_mut().zip(&b.contours) {
            for (p, q) in from.points.iter_mut().zip(&to.points) {
                for i in 0..2 {
                    p[i] += (q[i] - p[i]) * t;
                }
            }
        }
    }
    pub fn outlines(&self, size: Vec2) -> Vec<Vec<Pos2>> {
        self.contours
            .iter()
            .map(|c| {
                let points: Vec<Vec2> = c
                    .points
                    .iter()
                    .map(|p| (Vec2::from(*p) - Vec2::splat(0.5)) * size)
                    .collect();
                let n = points.len();
                if !c.smooth || n < 3 {
                    return points.into_iter().map(Vec2::to_pos2).collect();
                }
                // Closed Catmull-Rom spline through the control points.
                let mut line = Vec::with_capacity(n * 8);
                for i in 0..n {
                    let [a, b, c, d] = [n - 1, 0, 1, 2].map(|j| points[(i + j) % n]);
                    for j in 0..8 {
                        let t = j as f32 / 8.;
                        let v = b
                            + ((c - a)
                                + ((a * 2. - b * 5. + c * 4. - d) + (b * 3. - a - c * 3. + d) * t)
                                    * t)
                                * (0.5 * t);
                        line.push(v.to_pos2());
                    }
                }
                line
            })
            .collect()
    }
}
#[derive(Default)]
pub struct Edit {
    layer: String,
    contour: usize,
    point: Option<usize>,
    cursor: Option<Pos2>,
    dragging: bool,
    pad_move: bool,
    stage: Option<Rect>,
}

pub fn editing(s: &EditorState) -> bool {
    s.inspector_open
        && s.tab == InspectorTab::EditShape
        && !s.is_multi()
        && s.selected().is_some_and(|l| l.vector.is_some())
}
pub fn start(s: &mut EditorState) {
    s.add_layer(
        LayerKind::Shape,
        "Shape",
        "Vector",
        Color32::from_rgb(198, 182, 151),
    );
    let l = s.selected_mut().unwrap();
    l.scale = [1., 1.];
    l.position = [0.5, 0.5];
    l.vector = Some(Path {
        contours: vec![Contour::default()],
        keys: vec![],
    });
    s.tab = InspectorTab::EditShape;
    s.vector_edit = Edit::default();
}
fn prepare(s: &mut EditorState) {
    let l = s.selected().unwrap();
    let path = l.vector.as_ref().unwrap();
    let same = s.vector_edit.layer == l.id;
    let index = if same {
        s.vector_edit
            .contour
            .min(path.contours.len().saturating_sub(1))
    } else {
        0
    };
    let count = path.contours.get(index).map_or(0, |c| c.points.len());
    if !same {
        s.vector_edit = Edit {
            layer: l.id.clone(),
            ..Default::default()
        };
    }
    let e = &mut s.vector_edit;
    e.contour = index;
    e.point = e.point.filter(|&p| p < count);
}

fn key_at(path: &Path, t: f32, fps: f32) -> Option<usize> {
    path.keys
        .iter()
        .position(|k| (k.time_sec * fps).round() == (t * fps).round())
}
fn save_key(path: &mut Path, t: f32, fps: f32, toggle: bool) {
    if let Some(i) = key_at(path, t, fps) {
        if toggle {
            path.keys.remove(i);
            path.sample(t);
        } else {
            path.keys[i].contours.clone_from(&path.contours);
        }
    } else if toggle || !path.keys.is_empty() {
        path.keys.push(PathKey {
            time_sec: (t * fps).round() / fps,
            contours: path.contours.clone(),
        });
        path.keys.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
    }
}
pub fn toggle_key(s: &mut EditorState) {
    if !editing(s) {
        return;
    }
    let (time, fps) = (s.playhead_sec, s.fps());
    s.record_history();
    save_key(
        s.selected_mut().unwrap().vector.as_mut().unwrap(),
        time,
        fps,
        true,
    );
    s.dirty = true;
}

// Fit a new shape's transform box without moving the artwork. Once a rig,
// pivot or animation defines its frame, keep the coordinate system stable.
fn fit(l: &mut Layer) {
    if l.binding.is_some()
        || l.pivot.is_some()
        || !l.transform_keyframes.is_empty()
        || l.rotation != 0.
        || l.skew_x != 0.
        || l.skew_y != 0.
        || l.z != 0.
        || !l.effects.is_empty()
    {
        return;
    }
    let path = l.vector.as_mut().unwrap();
    if !path.keys.is_empty() {
        return;
    }
    let mut bounds = Rect::NOTHING;
    for c in &path.contours {
        for &p in &c.points {
            bounds.extend_with(Pos2::from(p));
        }
    }
    if !bounds.is_finite() {
        return;
    }
    let old = Vec2::from(l.scale);
    let size = (bounds.size() * old).max(Vec2::splat(0.02));
    l.position = (Vec2::from(l.position) + (bounds.center() - Pos2::new(0.5, 0.5)) * old).into();
    l.scale = size.into();
    for c in &mut path.contours {
        for p in &mut c.points {
            *p = ((Pos2::from(*p) - bounds.center()) * old / size + Vec2::splat(0.5)).into();
        }
    }
}
fn change(s: &mut EditorState, record: bool, edit: impl FnOnce(&mut Vec<Contour>, &mut Edit)) {
    if record {
        s.record_history();
    }
    let (t, fps) = (s.playhead_sec, s.fps());
    let mut e = std::mem::take(&mut s.vector_edit);
    let l = s.selected_mut().unwrap();
    let path = l.vector.as_mut().unwrap();
    if path.contours.is_empty() {
        path.contours.push(Contour::default());
    }
    edit(&mut path.contours, &mut e);
    save_key(path, t, fps, false);
    fit(l);
    s.vector_edit = e;
    s.dirty = true;
}
fn insert(s: &mut EditorState, uv: [f32; 2]) {
    change(s, true, |cs, e| {
        let points = &mut cs[e.contour].points;
        let i = e.point.map_or(points.len(), |i| i + 1);
        points.insert(i, uv);
        e.point = Some(i);
        e.cursor = None;
    });
}
fn add_contour(s: &mut EditorState) {
    prepare(s);
    change(s, true, |cs, e| {
        e.contour = cs
            .iter()
            .position(|c| c.points.is_empty())
            .unwrap_or_else(|| {
                cs.push(Contour::default());
                cs.len() - 1
            });
        e.point = None;
        e.cursor = None;
    });
}

fn screen(l: &Layer, stage: Rect, rig: &crate::rig::Frame, uv: [f32; 2]) -> Pos2 {
    let center = stage.lerp_inside(l.position);
    let local = (Vec2::from(uv) - Vec2::splat(0.5))
        * (stage.size() * Vec2::from(l.scale).abs()).max(Vec2::splat(1.));
    let p = center + egui::emath::Rot2::from_angle(l.rotation.to_radians()) * local;
    rig.map(l, stage, crate::viewport::skew_point(l, center, p))
}
fn local(l: &Layer, stage: Rect, rig: &crate::rig::Frame, pos: Pos2) -> [f32; 2] {
    let p = rig.unmap(&l.id, stage, stage.clamp(pos));
    crate::viewport::unbounded_uv(stage, l, p)
}
pub fn stage(
    s: &mut EditorState,
    stage: Rect,
    rig: &crate::rig::Frame,
    resp: &egui::Response,
    painter: &egui::Painter,
) {
    prepare(s);
    if let Some(old) = s.vector_edit.stage.filter(|old| *old != stage) {
        if let Some(pos) = s.vector_edit.cursor {
            s.vector_edit.cursor =
                Some(stage.lerp_inside((pos - old.min) / old.size().max(Vec2::splat(1.))));
        }
    }
    s.vector_edit.stage = Some(stage);
    let l = s.selected().unwrap();
    let path = l.vector.as_ref().unwrap();
    let e = &s.vector_edit;
    let input = resp
        .ctx
        .input(|i| i.pointer.press_origin())
        .or(resp.interact_pointer_pos());
    let mut nearest = None;
    let mut distance = 13.;
    for (ci, c) in path.contours.iter().enumerate() {
        let mut line = vec![];
        for (pi, &uv) in c.points.iter().enumerate() {
            let pos = screen(l, stage, rig, uv);
            line.push(pos);
            if let Some(d) = input.map(|p| p.distance(pos)).filter(|d| *d < distance) {
                nearest = Some((ci, pi));
                distance = d;
            }
        }
        if ci == e.contour && line.len() > 1 {
            if c.smooth {
                let size = stage.size() * Vec2::from(l.scale).abs();
                line = path.outlines(size)[ci]
                    .iter()
                    .map(|pt| {
                        screen(
                            l,
                            stage,
                            rig,
                            (pt.to_vec2() / size.max(Vec2::splat(0.001)) + Vec2::splat(0.5)).into(),
                        )
                    })
                    .collect();
            }
            painter.add(egui::Shape::line(line, Stroke::new(1., Color32::WHITE)));
        }
        for (pi, &uv) in c.points.iter().enumerate() {
            let pos = screen(l, stage, rig, uv);
            painter.circle(
                pos,
                5.,
                if ci == e.contour && Some(pi) == e.point {
                    theme::palette().mint
                } else {
                    Color32::from_gray(194)
                },
                Stroke::new(1., Color32::BLACK),
            );
        }
    }
    let cursor = e.cursor.unwrap_or_else(|| {
        e.point
            .and_then(|i| path.contours[e.contour].points.get(i))
            .map_or(stage.center(), |&p| screen(l, stage, rig, p))
    });
    for dir in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
        painter.line_segment(
            [cursor + dir * 6., cursor + dir * 12.],
            Stroke::new(1.5, Color32::WHITE),
        );
    }
    let Some(pos) = resp.interact_pointer_pos() else {
        return;
    };
    let uv = local(l, stage, rig, pos);
    if resp.clicked() || resp.drag_started() {
        s.vector_edit.dragging = false;
        if let Some((ci, pi)) = nearest {
            let e = &mut s.vector_edit;
            e.point = Some(pi);
            e.contour = ci;
            e.cursor = None;
            e.dragging = resp.drag_started();
            if e.dragging {
                s.record_history();
            }
        } else if resp.clicked() {
            insert(s, uv);
        }
    }
    if resp.dragged() || resp.drag_stopped() {
        if s.vector_edit.dragging && s.vector_edit.point.is_some() {
            change(s, false, |cs, e| {
                cs[e.contour].points[e.point.unwrap()] = uv
            });
        } else {
            s.vector_edit.cursor = Some(stage.clamp(pos));
        }
        if resp.drag_stopped() {
            s.vector_edit.dragging = false;
        }
    }
}

fn plus(ui: &mut egui::Ui, r: Rect, tip: &str) -> egui::Response {
    let response = ui.interact(r, ui.make_persistent_id(tip), Sense::click());
    let p = theme::palette();
    let stroke = Stroke::new(1.4, if response.hovered() { p.mint } else { p.text });
    ui.painter().circle_stroke(r.center(), 9., stroke);
    for dir in [Vec2::X, Vec2::Y] {
        ui.painter()
            .line_segment([r.center() - dir * 5., r.center() + dir * 5.], stroke);
    }
    response.on_hover_text(tip)
}
pub fn header(ui: &mut egui::Ui, s: &mut EditorState, r: Rect) {
    let active = key_at(
        s.selected().unwrap().vector.as_ref().unwrap(),
        s.playhead_sec,
        s.fps(),
    )
    .is_some();
    let (key, add) = r.split_left_right_at_fraction(0.5);
    ui.painter()
        .rect_filled(r, 4., theme::palette().surface_hover);
    if widgets::transport_button(ui, key, Icon::Keyframe, 19., active, "Point keyframe").clicked() {
        toggle_key(s);
    }
    if plus(ui, add, "Add contour").clicked() {
        add_contour(s);
    }
}
fn point_list(ui: &mut egui::Ui, s: &mut EditorState, r: Rect) {
    let e = &s.vector_edit;
    let ci = e.contour;
    let l = s.selected().unwrap();
    let rig = crate::rig::Frame::new(s);
    let project = Rect::from_min_size(
        Pos2::ZERO,
        Vec2::new(s.project.width as f32, s.project.height as f32),
    );
    let c = l.vector.as_ref().unwrap().contours.get(ci);
    let mut chosen = None;
    let mut moved = None;
    let before = s.edit_snapshot(ui);
    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(r));
        let Some(c) = c else {
            return;
        };
        ui.heading(format!("Contour {}", ci + 1));
        ui.add_space(6.);
        if c.points.is_empty() {
            ui.weak("Tap the canvas to place points or use the pad below.");
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt(("point-list", ci))
            .show(ui, |ui| {
                for (i, &pt) in c.points.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(e.point == Some(i), format!("{:02}", i + 1))
                                .clicked()
                            {
                                chosen = Some(i);
                            }
                            let mut p = screen(l, project, &rig, pt);
                            let x = ui
                                .add(
                                    egui::DragValue::new(&mut p.x)
                                        .prefix("X ")
                                        .speed(1.)
                                        .fixed_decimals(1),
                                )
                                .changed();
                            let y = ui
                                .add(
                                    egui::DragValue::new(&mut p.y)
                                        .prefix("Y ")
                                        .speed(1.)
                                        .fixed_decimals(1),
                                )
                                .changed();
                            if x || y {
                                moved = Some((i, local(l, project, &rig, p)));
                                chosen = Some(i);
                            }
                        })
                    });
                }
            });
    });
    if let Some(i) = chosen {
        s.vector_edit.point = Some(i);
        s.vector_edit.cursor = None;
    }
    if let Some((i, pt)) = moved {
        change(s, false, |cs, _| cs[ci].points[i] = pt);
        s.record_edit(ui, before);
    }
}

pub fn panel(ui: &mut egui::Ui, s: &mut EditorState) {
    prepare(s);
    let p = theme::palette();
    let mut a = ui.available_rect_before_wrap();
    if !crate::mobile::stacked(ui.ctx().content_rect().size()) {
        let top = a.top();
        a.min.y = (a.bottom() - 260.).max(a.top());
        if a.top() - top > 80. {
            point_list(
                ui,
                s,
                Rect::from_min_max(Pos2::new(a.left(), top), a.right_top()).shrink(12.),
            );
        }
    }
    let w = (a.width() / 6.).clamp(36., 60.);
    let (left, rest) = a.split_left_right_at_x(a.left() + w);
    let (pad, right) = rest.split_left_right_at_x(a.right() - w);
    ui.painter().rect_filled(a, 0., p.panel_alt);
    ui.painter().rect_filled(pad, 3., p.card);
    let slot = |i: usize| {
        Rect::from_min_size(
            left.min + Vec2::Y * (i as f32 * left.height() / 4.),
            Vec2::new(w, left.height() / 4.),
        )
    };
    if widgets::transport_button(
        ui,
        slot(0),
        Icon::ArrowLeft,
        20.,
        false,
        "Finish editing points",
    )
    .clicked()
    {
        s.tab = InspectorTab::LayerActions;
        return;
    }
    let path = s.selected().unwrap().vector.as_ref().unwrap();
    let e = &s.vector_edit;
    let count = path.contours.len();
    let selected = e.point;
    let ci = e.contour;
    let smooth = path.contours.get(ci).is_some_and(|c| c.smooth);
    let points = path.contours.get(ci).map_or(0, |c| c.points.len());
    let mode = e.pad_move && selected.is_some();
    let center = slot(1).center();
    let color = if smooth { p.mint } else { p.text };
    ui.painter()
        .circle_stroke(center, 9., Stroke::new(1., color));
    for d in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
        ui.painter().circle_filled(center + d * 9., 2., color);
    }
    if ui
        .interact(slot(1), ui.make_persistent_id("smooth"), Sense::click())
        .on_hover_text("Smooth contour")
        .clicked()
    {
        change(s, true, |cs, _| cs[ci].smooth = !smooth);
    }
    if let Some(i) = selected {
        if widgets::transport_button(ui, slot(2), Icon::Delete, 18., false, "Remove point")
            .clicked()
        {
            change(s, true, |cs, e| {
                cs[ci].points.remove(i);
                e.point = None;
                e.pad_move = false;
            });
        }
    } else {
        widgets::paint_icon(
            ui.painter(),
            Icon::Delete,
            Rect::from_center_size(slot(2).center(), Vec2::splat(18.)),
            p.text_dim,
        );
    }
    let menu = plus(ui, slot(3), "Contours");
    egui::Popup::menu(&menu)
        .frame(egui::Frame::popup(ui.style().as_ref()).fill(p.surface_hover))
        .show(|ui| {
            ui.set_min_width(164.);
            if ui.button("+   Add Contour").clicked() {
                add_contour(s);
                ui.close();
                return;
            }
            egui::ScrollArea::vertical()
                .max_height(144.)
                .show(ui, |ui| {
                    for i in 0..count {
                        if ui
                            .selectable_label(i == ci, format!("Contour {}", i + 1))
                            .clicked()
                        {
                            s.vector_edit.contour = i;
                            s.vector_edit.point = None;
                            s.vector_edit.cursor = None;
                            ui.close();
                        }
                    }
                });
            if ui
                .add_enabled(count > 1, egui::Button::new("Delete Contour"))
                .clicked()
            {
                change(s, true, |cs, e| {
                    cs.remove(ci);
                    e.contour = ci.saturating_sub(1);
                    e.point = None;
                    e.cursor = None;
                });
                ui.close();
            }
        });
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            let pt = pad.center() + (pad.size() * 0.5 - Vec2::splat(8.)) * Vec2::new(x, y);
            ui.painter().add(egui::Shape::line(
                vec![pt - Vec2::X * (x * 10.), pt, pt - Vec2::Y * (y * 10.)],
                Stroke::new(1.3, p.text_muted),
            ));
        }
    }
    let (move_button, add_button) = right.split_top_bottom_at_fraction(0.5);
    let line = Stroke::new(1.2, p.text_muted);
    let top = move_button.center();
    let bottom = add_button.center();
    ui.painter().line_segment([top, bottom], line);
    ui.painter()
        .circle_filled(top, 5., if mode { p.mint } else { p.text_muted });
    for d in [Vec2::X, Vec2::Y] {
        ui.painter().line_segment(
            [bottom - d * 7., bottom + d * 7.],
            Stroke::new(1.6, if mode { p.text_muted } else { p.mint }),
        );
    }
    if ui
        .interact(
            move_button,
            ui.make_persistent_id("move-point"),
            Sense::click(),
        )
        .on_hover_text("Move selected point")
        .clicked()
        && points > 0
    {
        s.vector_edit.point = Some(selected.unwrap_or(points - 1));
        s.vector_edit.pad_move = true;
        s.vector_edit.cursor = None;
    }
    if ui
        .interact(
            add_button,
            ui.make_persistent_id("insert-point"),
            Sense::click(),
        )
        .on_hover_text("Place next point")
        .clicked()
    {
        s.vector_edit.pad_move = false;
    }
    let hint = if mode {
        "Swipe to move the\nselected point"
    } else if pad.width() < 200. {
        "Swipe to position\nTap to place a point"
    } else {
        "Swipe here to position next\npoint, then tap here to place it"
    };
    ui.painter().text(
        pad.center(),
        Align2::CENTER_CENTER,
        hint,
        theme::font_medium((pad.width() / 17.).clamp(10., 14.)),
        p.text_muted,
    );
    let resp = ui.interact(
        pad,
        ui.make_persistent_id("point-pad"),
        Sense::click_and_drag(),
    );
    if resp.dragged() || resp.clicked() {
        let Some(stage) = s.vector_edit.stage else {
            return;
        };
        let rig = crate::rig::Frame::new(s);
        let l = s.selected().unwrap();
        let e = &s.vector_edit;
        let current = e
            .point
            .and_then(|i| l.vector.as_ref()?.contours.get(e.contour)?.points.get(i))
            .map(|&uv| screen(l, stage, &rig, uv));
        let start = e.cursor.or(current).unwrap_or(stage.center());
        let pos = stage.clamp(start + resp.drag_delta());
        let uv = local(l, stage, &rig, pos);
        if mode && resp.dragged() {
            if let Some(i) = selected {
                change(s, resp.drag_started(), |cs, _| cs[ci].points[i] = uv);
            }
        } else if !mode {
            if resp.clicked() {
                if current.is_none_or(|c| c.distance(pos) > 0.5) {
                    insert(s, uv);
                }
            } else {
                s.vector_edit.cursor = Some(pos);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exoalight_shared::project::{FrameRate, Project};
    fn scene() -> EditorState {
        let mut p = Project::new(
            "vec",
            "Points",
            960,
            540,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        p.duration_frames = 120;
        let mut s = EditorState::new(p, None);
        start(&mut s);
        prepare(&mut s);
        s
    }
    #[test]
    fn vector_transform_roundtrip_and_animation() {
        let mut s = scene();
        let stage = Rect::from_min_size(Pos2::new(17., 30.), Vec2::new(360., 202.5));
        let rig = crate::rig::Frame::new(&s);
        for p in [[0.2, 0.4], [0.5, 0.3], [0.8, 0.7]] {
            let uv = local(s.selected().unwrap(), stage, &rig, stage.lerp_inside(p));
            insert(&mut s, uv);
        }
        let l = s.selected_mut().unwrap();
        assert!((l.scale[0] - 0.6).abs() < 0.001);
        l.rotation = 15.;
        l.skew_x = 9.;
        let pos = screen(l, stage, &rig, [0.3, 0.4]);
        let uv = local(l, stage, &rig, pos);
        assert!((uv[0] - 0.3).abs() < 0.001 && (uv[1] - 0.4).abs() < 0.001);
        toggle_key(&mut s);
        s.seek(1.);
        change(&mut s, true, |cs, _| cs[0].points[0][0] = 0.5);
        s.layers[0].shift_time(0.25);
        s.sync_project().unwrap();
        let mut reopened = EditorState::new(
            serde_json::from_slice(&serde_json::to_vec(&s.project).unwrap()).unwrap(),
            None,
        );
        reopened.seek(0.75);
        let path = reopened.layers[0].vector.as_ref().unwrap();
        assert_eq!(path.keys.len(), 2);
        assert!((path.contours[0].points[0][0] - 0.25).abs() < 0.001);
        assert!(crate::viewport::export_svg(&reopened)
            .unwrap()
            .contains("fill-rule=\"evenodd\""));
    }
}
