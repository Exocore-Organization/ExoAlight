//! Non-destructive controller transforms in project pixels. Group containment
//! and timeline order are independent of the parent relationship.
use crate::motion_effects as fx;
use crate::state::{collect_layers, EditorState, Layer, LayerKind};
use crate::{theme, widgets};
use eframe::egui::{self, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Matrix(pub [f32; 6], pub f32);
impl Matrix {
    const ID: Self = Self([1., 0., 0., 1., 0., 0.], 0.);
    fn translation(x: f32, y: f32) -> Self {
        Self([1., 0., 0., 1., x, y], 0.)
    }
    fn compose(self, rhs: Self) -> Self {
        let [a, b, c, d, x, y] = self.0;
        let [e, f, g, h, u, v] = rhs.0;
        Self(
            [
                a * e + c * f,
                b * e + d * f,
                a * g + c * h,
                b * g + d * h,
                a * u + c * v + x,
                b * u + d * v + y,
            ],
            self.1 + rhs.1,
        )
    }
    fn point(self, x: f32, y: f32) -> [f32; 2] {
        let [a, b, c, d, u, v] = self.0;
        [a * x + c * y + u, b * x + d * y + v]
    }
    pub fn inverse(self) -> Option<Self> {
        let [a, b, c, d, x, y] = self.0;
        let det = a * d - b * c;
        if !det.is_finite() || det.abs() < 1e-7 {
            return None;
        }
        Some(Self(
            [
                d / det,
                -b / det,
                -c / det,
                a / det,
                (c * y - d * x) / det,
                (b * x - a * y) / det,
            ],
            -self.1,
        ))
    }
}

/// A 3x3 homography mapping stage-space points. Affine bindings keep using
/// `Matrix` so saved projects stay compatible; perspective rotation uses this.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Projective(pub [f32; 9]);
impl Projective {
    const ID: Self = Self([1., 0., 0., 0., 1., 0., 0., 0., 1.]);
    fn from_matrix(m: Matrix) -> Self {
        let [a, b, c, d, x, y] = m.0;
        Self([a, c, x, b, d, y, 0., 0., 1.])
    }
    fn translation(x: f32, y: f32) -> Self {
        Self([1., 0., x, 0., 1., y, 0., 0., 1.])
    }
    fn compose(self, rhs: Self) -> Self {
        let mut out = [0.; 9];
        for r in 0..3 {
            for c in 0..3 {
                out[r * 3 + c] = (0..3).map(|k| self.0[r * 3 + k] * rhs.0[k * 3 + c]).sum();
            }
        }
        Self(out)
    }
    fn point(self, x: f32, y: f32) -> [f32; 2] {
        let [a, b, c, d, e, f, g, h, i] = self.0;
        let mut w = g * x + h * y + i;
        if w.abs() < 1e-6 {
            w = if w < 0. { -1e-6 } else { 1e-6 };
        }
        [(a * x + b * y + c) / w, (d * x + e * y + f) / w]
    }
    fn inverse(self) -> Option<Self> {
        let [a, b, c, d, e, f, g, h, i] = self.0;
        let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
        if !det.is_finite() || det.abs() < 1e-12 {
            return None;
        }
        let inv = 1. / det;
        Some(Self(
            [
                (e * i - f * h) * inv,
                (c * h - b * i) * inv,
                (b * f - c * e) * inv,
                (f * g - d * i) * inv,
                (a * i - c * g) * inv,
                (c * d - a * f) * inv,
                (d * h - e * g) * inv,
                (b * g - a * h) * inv,
                (a * e - b * d) * inv,
            ]
            .map(|v| if v.abs() < 1e-7 { 0. } else { v }),
        ))
    }
    #[cfg(test)]
    fn affine(self) -> Option<Matrix> {
        let [a, b, c, d, e, f, g, h, i] = self.0;
        if g.abs() > 1e-6 || h.abs() > 1e-6 || i.abs() < 1e-9 {
            return None;
        }
        let scale = |v: f32| {
            let v = (v / i).clamp(-1e6, 1e6);
            if v.abs() < 1e-7 { 0. } else { v }
        };
        Some(Matrix(
            [scale(a), scale(d), scale(b), scale(e), scale(c), scale(f)],
            0.,
        ))
    }
    /// Nearest affine map for test-only SVG snapshots that cannot express a
    /// projective homography. Real rendering always uses `point`.
    #[cfg(test)]
    pub(crate) fn approx_affine(self) -> Matrix {
        if let Some(m) = self.affine() {
            return m;
        }
        let [x0, y0] = self.point(0., 0.);
        let [x1, y1] = self.point(1., 0.);
        let [x2, y2] = self.point(0., 1.);
        Matrix([x1 - x0, y1 - y0, x2 - x0, y2 - y0, x0, y0], 0.)
    }
    fn on_stage(self, stage: Rect, width: f32, p: Pos2) -> Pos2 {
        let s = stage.width() / width;
        let v = (p - stage.min) / s;
        let [x, y] = self.point(v.x, v.y);
        stage.min + Vec2::new(x, y) * s
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Binding {
    pub parent_id: Option<String>,
    inverse_bind: Matrix,
    offset: Matrix,
    locked: bool,
}

/// The local anchor and its fixed compensation are in project pixels.
/// Moving the anchor preserves the pose at the current frame, including shear.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct Pivot {
    anchor: [f32; 2],
    correction: [f32; 2],
}

fn linear(l: &Layer) -> Matrix {
    let [sx, sy] = l.scale;
    let (s, c) = l.rotation.to_radians().sin_cos();
    let kx = l.skew_x.clamp(-75., 75.).to_radians().tan();
    let ky = l.skew_y.clamp(-75., 75.).to_radians().tan();
    Matrix(
        [
            (c + kx * s) * sx,
            (s + ky * c) * sx,
            (kx * c - s) * sy,
            (c - ky * s) * sy,
            0.,
            0.,
        ],
        l.z,
    )
}

/// Perspective tilt around the layer center. Rotations compose as R = Rx * Ry
/// and project the plane z = 0 through a pinhole at the camera distance.
fn tilt(l: &Layer, size: [f32; 2], distance: f32) -> Projective {
    if l.rotation_x == 0. && l.rotation_y == 0. {
        return Projective::ID;
    }
    let (sx, cx) = l.rotation_x.to_radians().sin_cos();
    let (sy, cy) = l.rotation_y.to_radians().sin_cos();
    let d = distance.max(1.);
    let center = [l.position[0] * size[0], l.position[1] * size[1]];
    // On the z = 0 plane: X' = cy*x, Y' = sx*sy*x + cx*y,
    // Z = -cx*sy*x + sx*y. Screen projection divides by (1 + Z/d), matching
    // the depth scale above where positive Z recedes from the camera.
    let rotation = Projective([
        cy,
        0.,
        0.,
        sx * sy,
        cx,
        0.,
        -cx * sy / d,
        sx / d,
        1.,
    ]);
    Projective::translation(center[0], center[1])
        .compose(rotation)
        .compose(Projective::translation(-center[0], -center[1]))
}

fn pivot_offset(l: &Layer) -> Matrix {
    let Some(p) = l.pivot else { return Matrix::ID };
    let [dx, dy] = linear(l).point(p.anchor[0], p.anchor[1]);
    Matrix::translation(p.correction[0] - dx, p.correction[1] - dy)
}

fn local(l: &Layer, size: [f32; 2]) -> Matrix {
    Matrix::translation(l.position[0] * size[0], l.position[1] * size[1])
        .compose(pivot_offset(l))
        .compose(linear(l))
}

impl Layer {
    pub(crate) fn anchor_offset(&self, scale: f32) -> Vec2 {
        let Some(p) = self.pivot else {
            return Vec2::ZERO;
        };
        let [x, y] = linear(self).point(p.anchor[0], p.anchor[1]);
        Vec2::new(x, y) * scale
    }
    pub(crate) fn set_anchor_offset(&mut self, delta: Vec2) {
        let Some(inverse) = linear(self).inverse() else {
            return;
        };
        let offset = pivot_offset(self);
        self.pivot = Some(Pivot {
            anchor: inverse.point(delta.x, delta.y),
            correction: offset.point(delta.x, delta.y),
        });
    }
}

// Stretch in the layer's local axes about the compensated joint. Both
// artwork and children see this correction, without modifying source keys.
fn assist(l: &Layer, size: [f32; 2], state: &EditorState) -> Matrix {
    let Some(e) = fx::active(l, "scaleassist") else {
        return Matrix::ID;
    };
    let [x, y] = fx::stretch(e, fx::frame(state, l));
    if x == 1. && y == 1. {
        return Matrix::ID;
    }
    let [dx, dy] = l.pivot.map_or([0., 0.], |p| p.correction);
    let axes = Matrix::translation(l.position[0] * size[0] + dx, l.position[1] * size[1] + dy)
        .compose(linear(l));
    let Some(inv) = axes.inverse() else {
        return Matrix::ID;
    };
    axes.compose(Matrix([x, 0., 0., y, 0., 0.], 0.))
        .compose(inv)
}

// Resolve chains iteratively. Invalid or cyclic links in imported metadata
// cannot recurse indefinitely. An unlinked layer keeps its original pose.
fn inherited(
    layer: &Layer,
    all: &HashMap<&str, &Layer>,
    size: [f32; 2],
    state: &EditorState,
) -> Option<Matrix> {
    let mut chain = Vec::new();
    let mut current = layer;
    while let Some(binding) = &current.binding {
        if chain.len() >= all.len() {
            return None;
        }
        chain.push((current, binding));
        let Some(id) = binding.parent_id.as_deref() else {
            break;
        };
        current = *all.get(id)?;
    }
    let mut world = Matrix::ID;
    for (child, binding) in chain.into_iter().rev() {
        let Some(id) = binding.parent_id.as_deref() else {
            world = binding.offset;
            continue;
        };
        let parent = all[id];
        let delta = world
            .compose(assist(parent, size, state))
            .compose(local(parent, size))
            .compose(binding.inverse_bind);
        world = delta.compose(binding.offset);
        let [position, rotation, scale] =
            fx::inheritance(child, fx::frame(state, child), binding.locked);
        if [position, rotation, scale] != [1., 1., 1.] {
            // Keep the attachment point moving while removing inherited rotation.
            let [dx, dy] = child.pivot.map_or([0., 0.], |p| p.correction);
            let x = child.position[0] * size[0] + dx;
            let y = child.position[1] * size[1] + dy;
            let [u, v] = world.point(x, y);
            let [a, b, c, d, _, _] = delta.0;
            let [base_x, base_y] = binding.offset.point(x, y);
            let (sin, cos) = (rotation * b.atan2(a)).sin_cos();
            let sx = 1. + (a.hypot(b) - 1.) * scale;
            let sy = 1. + (c.hypot(d) - 1.) * scale;
            let axes = if scale == 1. && rotation == 1. {
                [a, b, c, d, 0., 0.]
            } else {
                [cos * sx, sin * sx, -sin * sy, cos * sy, 0., 0.]
            };
            let filtered = Matrix(axes, delta.1 * position).compose(binding.offset);
            let [old_x, old_y] = filtered.point(x, y);
            world = Matrix::translation(
                base_x + (u - base_x) * position - old_x,
                base_y + (v - base_y) * position - old_y,
            )
            .compose(filtered);
        }
    }
    Some(world)
}

fn layers_by_id(layers: &[Layer]) -> HashMap<&str, &Layer> {
    let mut flat = Vec::new();
    collect_layers(layers, &mut flat);
    flat.into_iter().map(|l| (l.id.as_str(), l)).collect()
}

#[derive(Clone, Copy, Default)]
struct Lens {
    distance: f32,
    focus: Option<(f32, f32, f32)>,
    fog: Option<crate::state::FogSettings>,
}

#[derive(Default)]
pub(crate) struct DepthEffect {
    pub blur: f32,
    pub fog: Option<([u8; 3], f32)>,
}

/// Use the editor's reference lens at 60 degrees and distance 935. The guide
/// and the active preview are inverse views, independent of workspace zoom.
pub(crate) fn lens_scale(state: &EditorState, camera: &Layer) -> f32 {
    let half_angle = state.fov.clamp(1., 179.).to_radians() * 0.5;
    let distance = (state.camera_distance - camera.z).max(1.);
    (935. / distance * (30_f32.to_radians().tan() / half_angle.tan())).clamp(0.125, 20.)
}

fn active_camera(layers: &[Layer], time: f32) -> Option<&Layer> {
    // Layers are stored front to back. A hidden or trimmed group hides its cameras too.
    layers.iter().find_map(|l| {
        if !l.visible || time < l.start_sec || time >= l.end_sec {
            None
        } else if l.kind == LayerKind::Camera {
            Some(l)
        } else {
            active_camera(&l.children, time)
        }
    })
}

#[derive(Default)]
pub(crate) struct Frame {
    pub width: f32,
    pub fps: f32,
    transforms: HashMap<String, Projective>,
    lens: Lens,
    depths: HashMap<String, f32>,
}
impl Frame {
    /// Project the scene through the live camera only in the editor. Keep the
    /// inverse alongside artwork transforms so pointer input follows the view.
    pub fn preview(state: &EditorState) -> Self {
        let mut frame = Self::new(state);
        if !state.camera_view {
            return frame;
        }
        let Some(camera) = active_camera(&state.layers, state.playhead_sec) else {
            return frame;
        };
        let w = frame.width;
        let h = state.project.height as f32;
        let zoom = lens_scale(state, camera);
        let (sin, cos) = (-camera.rotation).to_radians().sin_cos();
        let view = Matrix::translation(w * 0.5, h * 0.5)
            .compose(Matrix(
                [cos * zoom, sin * zoom, -sin * zoom, cos * zoom, 0., 0.],
                0.,
            ))
            .compose(Matrix::translation(
                -camera.position[0] * w,
                -camera.position[1] * h,
            ));
        if view != Matrix::ID {
            let mut layers = Vec::new();
            collect_layers(&state.layers, &mut layers);
            for layer in layers {
                let transform = Projective::from_matrix(view).compose(frame.get(&layer.id));
                frame.transforms.insert(layer.id.clone(), transform);
            }
        }
        frame
    }

    pub fn new(state: &EditorState) -> Self {
        let size = [state.project.width as f32, state.project.height as f32];
        let mut result = Self {
            width: size[0],
            fps: state.fps(),
            transforms: HashMap::new(),
            depths: HashMap::new(),
            lens: Lens {
                distance: state.camera_distance,
                focus: (state.focus_blur
                    && active_camera(&state.layers, state.playhead_sec).is_some())
                .then_some((
                    state.focus_distance,
                    state.depth_of_field,
                    state.blur_strength,
                )),
                fog: state.fog.then_some(state.fog_settings),
            },
        };
        fn needs(l: &Layer) -> bool {
            l.baked_tilt.is_some()
                || l.binding.is_some()
                || l.pivot.is_some()
                || l.z != 0.
                || l.rotation_x != 0.
                || l.rotation_y != 0.
                || fx::active(l, "scaleassist").is_some()
                || l.children.iter().any(needs)
        }
        if !state.layers.iter().any(needs) {
            return result;
        }
        fn collect_tilted<'a>(
            layers: &'a [Layer],
            ancestors: &mut Vec<Projective>,
            size: [f32; 2],
            distance: f32,
            out: &mut Vec<(&'a Layer, Projective)>,
        ) {
            for l in layers {
                let outer = ancestors
                    .iter()
                    .fold(Projective::ID, |acc, &t| acc.compose(t));
                let baked = l.baked_tilt.unwrap_or(Projective::ID);
                let own_tilt = tilt(l, size, distance);
                if l.is_group {
                    let prefix = outer.compose(baked).compose(own_tilt);
                    if prefix != Projective::ID {
                        out.push((l, prefix));
                    }
                    // Nested groups pass their complete contribution to the
                    // descendants. Outer ancestors are already in `ancestors`.
                    let contribution = baked.compose(own_tilt);
                    let pushed = contribution != Projective::ID;
                    if pushed {
                        ancestors.push(contribution);
                    }
                    collect_tilted(&l.children, ancestors, size, distance, out);
                    if pushed {
                        ancestors.pop();
                    }
                } else {
                    // `baked` sits outside inherited transforms (where the
                    // original group tilt was applied); its own tilt stays
                    // inside them. Keep the same order after ungrouping.
                    let prefix = outer.compose(baked);
                    if prefix != Projective::ID
                        || own_tilt != Projective::ID
                        || l.binding.is_some()
                        || l.pivot.is_some()
                        || l.z != 0.
                        || fx::active(l, "scaleassist").is_some()
                    {
                        out.push((l, prefix));
                    }
                }
            }
        }
        let all = layers_by_id(&state.layers);
        let distance = state.camera_distance.max(1.);
        let mut ancestors = Vec::new();
        let mut layers = Vec::new();
        collect_tilted(&state.layers, &mut ancestors, size, distance, &mut layers);
        for (l, prefix) in layers {
            let inherited = inherited(l, &all, size, state).unwrap_or(Matrix::ID);
            // Camera lies at -distance. Positive Z recedes. The stage has
            // already applied the lens zoom at the reference plane (Z = 0).
            let depth = distance + l.z + inherited.1;
            result.depths.insert(l.id.clone(), depth);
            let factor = distance / depth.max(distance * 0.05);
            let projection = Matrix(
                [
                    factor,
                    0.,
                    0.,
                    factor,
                    (1. - factor) * size[0] * 0.5,
                    (1. - factor) * size[1] * 0.5,
                ],
                0.,
            );
            let matrix = if l.is_group {
                // Groups are not drawn directly. Keep a transform for their
                // selection box so it follows own and ancestor 3D tilt.
                Projective::from_matrix(projection).compose(prefix)
            } else {
                Projective::from_matrix(projection)
                    .compose(prefix)
                    .compose(Projective::from_matrix(inherited))
                    .compose(tilt(l, size, distance))
                    .compose(Projective::from_matrix(assist(l, size, state)))
                    .compose(Projective::from_matrix(pivot_offset(l)))
            };
            if matrix.0.iter().all(|x| x.is_finite()) {
                result.transforms.insert(l.id.clone(), matrix);
            }
        }
        result
    }
    /// Project units measure distance along the view axis. The focus band
    /// straddles the focal plane. Blur grows with relative defocus outside it.
    pub fn depth_effect(&self, layer: &Layer) -> DepthEffect {
        if layer.kind == LayerKind::Camera {
            return DepthEffect::default();
        }
        let z = self
            .depths
            .get(&layer.id)
            .copied()
            .unwrap_or(self.lens.distance)
            .max(1.);
        let blur = self.lens.focus.map_or(0., |(focus, band, strength)| {
            let outside = ((z - focus).abs() - band * 0.5).max(0.);
            (outside / z * strength).clamp(0., 1.)
        });
        let fog = self.lens.fog.and_then(|f| {
            let a = ((z - f.near) / (f.far - f.near).max(1.)).clamp(0., 1.);
            (a > 0.).then_some((f.color, a))
        });
        DepthEffect { blur, fog }
    }
    pub fn get(&self, id: &str) -> Projective {
        self.transforms.get(id).copied().unwrap_or(Projective::ID)
    }
    pub fn active(&self, id: &str) -> bool {
        self.transforms.contains_key(id)
    }
    pub fn map(&self, layer: &Layer, stage: Rect, p: Pos2) -> Pos2 {
        if let Some(m) = self.transforms.get(&layer.id) {
            m.on_stage(stage, self.width, p)
        } else {
            p
        }
    }
    pub fn unmap(&self, id: &str, stage: Rect, p: Pos2) -> Pos2 {
        if let Some(m) = self.transforms.get(id).and_then(|m| m.inverse()) {
            m.on_stage(stage, self.width, p)
        } else {
            p
        }
    }
}

fn can_link(layer: &Layer) -> bool {
    !layer.is_group && layer.kind != LayerKind::Camera
}
fn valid_parent(parent: &Layer, selected: &[String], layers: &[Layer]) -> bool {
    let mut cursor = parent;
    for _ in 0..layers.len() {
        if selected.contains(&cursor.id) || !can_link(cursor) {
            return false;
        }
        let Some(id) = cursor.binding.as_ref().and_then(|b| b.parent_id.as_deref()) else {
            return true;
        };
        let Some(next) = layers.iter().find(|l| l.id == id) else {
            return false;
        };
        cursor = next;
    }
    false
}

impl EditorState {
    pub(crate) fn bind_selected(&mut self, parent: Option<&str>, locked: bool) -> bool {
        self.apply_binding(parent, locked, true)
    }

    fn new_null_parent(&mut self) -> bool {
        if self.selected_ids.is_empty()
            || self
                .active_layers()
                .iter()
                .any(|l| self.selected_ids.contains(&l.id) && !can_link(l))
        {
            return false;
        }
        let before = self.snapshot();
        let number = self
            .active_layers()
            .iter()
            .filter(|l| l.kind == LayerKind::Null)
            .count()
            + 1;
        let null = Layer::new(
            format!("Null {number}"),
            LayerKind::Null,
            "Null",
            LayerKind::Null.timeline_color(),
            0.,
            self.duration_sec,
        );
        let id = null.id.clone();
        self.active_layers_mut().insert(0, null);
        if !self.apply_binding(Some(&id), false, false) {
            self.active_layers_mut().remove(0);
            return false;
        }
        self.record_snapshot(before);
        self.multi_select_mode = false;
        self.select_layer(Some(id));
        self.tab = crate::state::InspectorTab::Transform;
        true
    }

    fn apply_binding(&mut self, parent: Option<&str>, locked: bool, history: bool) -> bool {
        let size = [self.project.width as f32, self.project.height as f32];
        let all = layers_by_id(&self.layers);
        let inverse_bind = if let Some(id) = parent {
            let Some(l) = self.active_layers().iter().find(|l| l.id == id) else {
                return false;
            };
            if !valid_parent(l, &self.selected_ids, self.active_layers()) {
                return false;
            }
            let Some(inverse) = inherited(l, &all, size, self).and_then(|m| {
                m.compose(assist(l, size, self))
                    .compose(local(l, size))
                    .inverse()
            }) else {
                return false;
            };
            inverse
        } else {
            Matrix::ID
        };
        let mut changes = Vec::new();
        for (i, l) in self.active_layers().iter().enumerate() {
            if !self.selected_ids.contains(&l.id) {
                continue;
            }
            if !can_link(l) {
                return false;
            }
            if parent.is_none()
                && l.binding
                    .as_ref()
                    .and_then(|b| b.parent_id.as_ref())
                    .is_none()
            {
                continue;
            }
            let offset = inherited(l, &all, size, self).unwrap_or(Matrix::ID);
            let binding = (parent.is_some() || offset != Matrix::ID).then(|| Binding {
                parent_id: parent.map(str::to_owned),
                inverse_bind,
                offset,
                locked,
            });
            changes.push((i, binding));
        }
        if changes.is_empty() {
            return false;
        }
        if history {
            self.record_history();
        }
        for (i, binding) in changes {
            self.active_layers_mut()[i].binding = binding;
        }
        self.dirty = true;
        true
    }

    pub(crate) fn detach_deleted(&mut self, ids: &HashSet<String>) {
        let size = [self.project.width as f32, self.project.height as f32];
        let all = layers_by_id(&self.layers);
        let offsets: HashMap<_, _> = all
            .values()
            .filter(|l| {
                l.binding
                    .as_ref()
                    .and_then(|b| b.parent_id.as_ref())
                    .is_some_and(|id| ids.contains(id))
            })
            .map(|l| {
                (
                    l.id.clone(),
                    inherited(l, &all, size, self).unwrap_or(Matrix::ID),
                )
            })
            .collect();
        fn detach(layers: &mut [Layer], offsets: &HashMap<String, Matrix>) {
            for l in layers {
                if let Some(&offset) = offsets.get(&l.id) {
                    l.binding = (offset != Matrix::ID).then_some(Binding {
                        parent_id: None,
                        offset,
                        inverse_bind: Matrix::ID,
                        locked: false,
                    });
                }
                detach(&mut l.children, offsets);
            }
        }
        if !offsets.is_empty() {
            detach(&mut self.layers, &offsets);
        }
    }
}

/// Move a removed group's projective tilt onto its children so ungrouping
/// keeps the rendered layout. The homography is stored outside the children's
/// local affine transforms; it serializes only when present.
pub(crate) fn bake_ungrouped_tilt(group: &mut Layer, size: [f32; 2], distance: f32) {
    if group.children.is_empty() {
        return;
    }
    let total = group
        .baked_tilt
        .unwrap_or(Projective::ID)
        .compose(tilt(group, size, distance));
    if total == Projective::ID {
        return;
    }
    for child in &mut group.children {
        let current = child.baked_tilt.unwrap_or(Projective::ID);
        let combined = total.compose(current);
        child.baked_tilt = (combined != Projective::ID).then_some(combined);
    }
}

pub(crate) fn group_controllers(layers: &[Layer]) -> HashSet<String> {
    let mut flat = Vec::new();
    collect_layers(layers, &mut flat);
    let parents: HashSet<_> = flat
        .iter()
        .filter_map(|l| l.binding.as_ref()?.parent_id.as_deref())
        .collect();
    flat.iter()
        .filter(|l| parents.contains(l.id.as_str()))
        .map(|l| l.id.clone())
        .collect()
}

impl Layer {
    pub(crate) fn inherits_from(&self, controllers: &HashSet<String>) -> bool {
        self.binding
            .as_ref()
            .and_then(|b| b.parent_id.as_ref())
            .is_some_and(|id| controllers.contains(id))
    }
}

pub fn remap(layers: &mut [Layer], mapping: &[(String, String)]) {
    for layer in layers {
        if let Some(id) = layer.binding.as_mut().and_then(|b| b.parent_id.as_mut()) {
            if let Some((_, new)) = mapping.iter().find(|(old, _)| old == id) {
                id.clone_from(new);
            }
        }
        remap(&mut layer.children, mapping);
    }
}

pub(crate) fn parent_button(ui: &mut egui::Ui, state: &mut EditorState, width: f32) {
    if state.selected_ids.is_empty()
        || state
            .active_layers()
            .iter()
            .any(|l| state.selected_ids.contains(&l.id) && !can_link(l))
    {
        return;
    }
    let current = state
        .selected()
        .and_then(|l| l.binding.as_ref())
        .and_then(|b| b.parent_id.clone());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.), egui::Sense::click());
    let color = if state.is_multi() {
        theme::palette().ink
    } else if current.is_some() || response.hovered() {
        theme::palette().accent
    } else {
        theme::palette().text_muted
    };
    widgets::paint_icon(
        ui.painter(),
        widgets::Icon::Parent,
        Rect::from_center_size(rect.center(), Vec2::splat(width.min(19.))),
        color,
    );
    let response = response.on_hover_text("Layer parenting");
    egui::Popup::menu(&response).show(|ui| {
        ui.set_min_width(182.);
        ui.strong("Parent layer");
        ui.spacing_mut().interact_size.y = 32.;
        let mut choice = None;
        if ui.selectable_label(current.is_none(), "None").clicked() {
            choice = Some((None, false));
        }
        if let Some(id) = current.as_ref().filter(|_| state.selected_ids.len() == 1) {
            let mut locked = state
                .selected()
                .and_then(|l| l.binding.as_ref())
                .is_some_and(|b| b.locked);
            if ui.checkbox(&mut locked, "Lock rotation").changed() {
                choice = Some((Some(id.clone()), locked));
            }
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height(220.)
            .show(ui, |ui| {
                for parent in state
                    .active_layers()
                    .iter()
                    .filter(|l| valid_parent(l, &state.selected_ids, state.active_layers()))
                {
                    if ui
                        .selectable_label(current.as_ref() == Some(&parent.id), &parent.name)
                        .clicked()
                    {
                        choice = Some((Some(parent.id.clone()), false));
                    }
                }
            });
        if ui.button("+ New Null parent").clicked() {
            state.new_null_parent();
            ui.close();
        } else if let Some((id, locked)) = choice {
            state.bind_selected(id.as_deref(), locked);
            ui.close();
        }
        if state.selected_ids.len() == 1
            && state.selected().is_some_and(|l| l.kind != LayerKind::Null)
            && ui.button("Adjust pivot").clicked()
        {
            state.tab = crate::state::InspectorTab::Transform;
            state.transform_subtab = crate::state::TransformSubTab::Rotation;
            ui.close();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inspector, viewport};
    use exoalight_shared::project::{FrameRate, Project};

    fn scene() -> EditorState {
        let mut p = Project::new(
            "test",
            "Links",
            1000,
            500,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        p.duration_frames = 180;
        let mut state = EditorState::new(p, None);
        for _ in 0..2 {
            state.add_layer(LayerKind::Shape, "Circle", "Circle", egui::Color32::WHITE);
        }
        state.layers[0].position = [0.6, 0.5];
        state
    }
    fn near(p: [f32; 2], q: [f32; 2]) {
        assert!(
            (p[0] - q[0]).abs() < 0.001 && (p[1] - q[1]).abs() < 0.001,
            "{p:?} != {q:?}"
        );
    }

    #[test]
    fn moving_pivot_preserves_sheared_pose_and_joint_position() {
        let mut state = scene();
        let l = &mut state.layers[0];
        l.rotation = 35.;
        l.scale = [0.6, 0.2];
        l.skew_x = 21.;
        let size = [1000., 500.];
        let before = local(l, size);
        l.set_anchor_offset(Vec2::new(83., -34.));
        let p = l.pivot.unwrap().anchor;
        near(before.point(5., 6.), local(l, size).point(5., 6.));
        l.rotation = 118.;
        l.scale = [0.8, 0.1];
        near(local(l, size).point(p[0], p[1]), [683., 216.]);
        let next = local(l, size);
        l.set_anchor_offset(Vec2::ZERO);
        near(next.point(15., 3.), local(l, size).point(15., 3.));
    }

    #[test]
    fn nested_motion_preserves_links_order_history_and_saved_pose() {
        let mut state = scene();
        let children: Vec<_> = state.layers.iter().map(|l| l.id.clone()).collect();
        state.selected_ids = children.clone();
        assert!(state.new_null_parent());
        let mid = state.selected_layer.clone().unwrap();
        state.undo();
        assert_eq!(state.layers.len(), 2);
        assert!(state.layers.iter().all(|l| l.binding.is_none()));
        state.redo();
        state.select_layer(Some(mid.clone()));
        assert!(state.new_null_parent());
        assert!(!state.bind_selected(Some(&children[0]), false));
        state.layers[1].position[0] += 0.1;
        state.layers[0].rotation = 90.;
        state.layers[0].scale = [2., 0.5];
        let frame = Frame::new(&state);
        near(frame.get(&children[0]).point(600., 250.), [500., 650.]);
        near(frame.get(&children[1]).point(500., 250.), [500., 450.]);
        let stage = Rect::from_min_size(egui::pos2(15., 26.), egui::vec2(400., 200.));
        let p = egui::pos2(301., 91.);
        let mapped = frame.map(&state.layers[2], stage, p);
        assert!(frame.unmap(&children[0], stage, mapped).distance(p) < 0.001);
        let svg = viewport::export_svg(&state).unwrap();
        assert_eq!(svg.matches("<ellipse").count(), 2);
        assert_eq!(svg.matches("matrix(").count(), 2);
        assert!(!svg.contains("<rect"));
        state.sync_project().unwrap();
        let json = serde_json::to_string(&state.project).unwrap();
        let mut saved = EditorState::new(serde_json::from_str(&json).unwrap(), None);
        assert_eq!(viewport::export_svg(&saved).unwrap(), svg);
        saved.select_layer(Some(mid));
        saved.delete_selected_layers();
        near(
            Frame::new(&saved).get(&children[0]).point(600., 250.),
            [500., 650.],
        );
        assert_eq!(saved.layers[1].id, children[0]);
        assert_eq!(saved.layers[2].id, children[1]);
    }

    #[test]
    fn grouped_null_moves_linked_art_once_and_duplicate_has_its_own_controller() {
        let mut state = scene();
        let child = state.layers[0].id.clone();
        assert!(state.new_null_parent());
        let parent = state.selected_layer.clone().unwrap();
        state.selected_ids = vec![parent.clone(), child.clone()];
        assert!(state.create_group_from_selection(crate::state::GroupMode::Normal));
        let group = &mut state.layers[0];
        let old = group.pose();
        group.position[0] += 0.1;
        group.transform_contents(old, 2.);
        let center = |s: &EditorState, index: usize| {
            let art = &s.layers[index].children[1];
            Frame::new(s)
                .get(&art.id)
                .point(art.position[0] * 1000., art.position[1] * 500.)
        };
        near(center(&state, 0), [700., 250.]);
        state.duplicate_selected_layers();
        let copy = &mut state.layers[0];
        assert_ne!(copy.children[0].id, parent);
        copy.children[0].position[1] += 0.2;
        near(center(&state, 0), [700., 350.]);
        near(center(&state, 1), [700., 250.]);
        state.seek(1.);
        state.split_at_playhead();
        state.layers[0].children[0].position[0] += 0.1;
        near(center(&state, 0), [800., 350.]);
        near(center(&state, 1), [700., 350.]);
        state.undo();
        near(center(&state, 0), [700., 350.]);
    }

    #[test]
    fn scale_assist_and_parenting_helper_respect_attachment_and_independent_locks() {
        let mut s = scene();
        let id = s.layers[0].id.clone();
        assert!(s.new_null_parent());
        assert!(inspector::add_catalog_effect(&mut s, "scaleassist"));
        s.layers[0].effects[0]
            .parameters
            .insert("scale".into(), 2.into());
        s.layers[0].rotation = 90.;
        s.select_layer(Some(id.clone()));
        assert!(inspector::add_catalog_effect(&mut s, "parenthelper"));
        let check = |s: &EditorState, x| Frame::new(s).get(&id).point(x, 250.);
        near(check(&s, 600.), [500., 450.]);
        near(check(&s, 610.), [500., 470.]);
        s.layers[1].effects[0]
            .parameters
            .insert("rotateMode".into(), 1.into());
        near(check(&s, 610.), [520., 450.]);
        s.layers[1].effects[0]
            .parameters
            .insert("scaleMode".into(), 1.into());
        near(check(&s, 610.), [510., 450.]);
        s.layers[1].effects[0]
            .parameters
            .insert("followPosition".into(), false.into());
        near(check(&s, 610.), [610., 250.]);
        s.layers[1].effects[0].enabled = false;
        near(check(&s, 610.), [500., 470.]);
    }

    #[test]
    fn rotation_lock_follows_position_and_rebinding_does_not_jump() {
        let mut state = scene();
        let id = state.layers[0].id.clone();
        let parent = state.layers[1].id.clone();
        state.layers[1].scale = [0., 1.];
        assert!(!state.bind_selected(Some(&parent), true));
        state.layers[1].scale = [1., 1.];
        assert!(state.bind_selected(Some(&parent), true));
        state.layers[1].rotation = 90.;
        let at = |s: &EditorState, x| Frame::new(s).get(&id).point(x, 250.);
        near(at(&state, 600.), [500., 350.]);
        near(at(&state, 610.), [510., 350.]);
        assert!(state.bind_selected(None, false));
        state.layers[1].rotation = 170.;
        near(at(&state, 610.), [510., 350.]);
        assert!(state.bind_selected(Some(&parent), false));
        near(at(&state, 610.), [510., 350.]);
    }

    #[test]
    fn keyframed_null_moves_near_planes_faster_and_limits_projection() {
        let mut state = scene();
        state.camera_distance = 1000.;
        state.selected_ids = state.layers.iter().map(|l| l.id.clone()).collect();
        assert!(state.new_null_parent());
        state.layers[1].z = -500.;
        state.layers[2].z = 1000.;
        inspector::keyframe(&mut state);
        state.seek(2.);
        state.layers[0].position[0] = 0.7;
        inspector::keyframe(&mut state);
        state.seek(1.);
        let frame = Frame::new(&state);
        near(
            frame.get(&state.layers[1].id).point(500., 250.),
            [700., 250.],
        );
        near(
            frame.get(&state.layers[2].id).point(500., 250.),
            [550., 250.],
        );
        state.layers[0].z = -5000.;
        let frame = Frame::new(&state);
        assert_eq!(frame.get(&state.layers[1].id).0[0], 20.);
    }

    #[test]
    fn x_and_y_rotation_project_perspective_and_round_trip() {
        let mut state = scene();
        state.camera_distance = 1000.;
        let id = state.layers[0].id.clone();
        let layer = &mut state.layers[0];
        layer.position = [0.5, 0.5];
        layer.rotation_y = 60.;
        let frame = Frame::new(&state);
        let m = frame.get(&id);
        // The center stays fixed, the right side gets closer (larger) and the
        // left side recedes, giving a trapezoid rather than an affine skew.
        near(m.point(500., 250.), [500., 250.]);
        let right = m.point(700., 250.);
        let left = m.point(300., 250.);
        assert!(right[0] - 500. > (left[0] - 500.).abs());
        let expected_right = 500. + 200. * 60_f32.to_radians().cos() / (1. - 60_f32.to_radians().sin() * 200. / 1000.);
        assert!((right[0] - expected_right).abs() < 0.01);
        assert!((right[1] - 250.).abs() < 0.01);
        assert!(m.inverse().is_some());

        state.layers[0].rotation_y = 0.;
        state.layers[0].rotation_x = 60.;
        let frame = Frame::new(&state);
        let m = frame.get(&id);
        near(m.point(500., 250.), [500., 250.]);
        let bottom = m.point(500., 450.);
        let top = m.point(500., 50.);
        assert!(top[1] < 250.); // top approaches camera and grows
        assert!(bottom[1] < 450. && bottom[1] > 250.); // bottom recedes and shrinks
        assert!(250. - top[1] > bottom[1] - 250.);
        assert!((top[0] - 500.).abs() < 0.01 && (bottom[0] - 500.).abs() < 0.01);

        state.layers[0].rotation_y = 35.;
        state.layers[0].rotation_x = -25.;
        let frame = Frame::new(&state);
        let stage = Rect::from_min_size(egui::pos2(15., 26.), egui::vec2(400., 200.));
        for p in [egui::pos2(31., 44.), egui::pos2(390., 60.), egui::pos2(210., 205.)] {
            let mapped = frame.map(&state.layers[0], stage, p);
            let back = frame.unmap(&id, stage, mapped);
            assert!(back.distance(p) < 0.01, "{p:?} -> {mapped:?} -> {back:?}");
        }
        // A tilted layer must trigger the mesh/projective rendering path.
        assert!(frame.active(&id));
    }

    #[test]
    fn group_tilt_projects_descendants_and_survives_scope_exit() {
        let mut state = scene();
        state.layers.truncate(1);
        state.layers[0].position = [0.5, 0.5];
        let art = state.layers[0].id.clone();
        state.select_layer(Some(art.clone()));
        assert!(state.create_group_from_selection(crate::state::GroupMode::Normal));
        let group = state.layers[0].id.clone();
        let child = state.layers[0].children[0].id.clone();
        state.layers[0].rotation_y = 55.;
        let frame = Frame::new(&state);
        assert!(frame.active(&child));
        let m = frame.get(&child);
        near(m.point(500., 250.), [500., 250.]);
        let right = m.point(700., 250.);
        let left = m.point(300., 250.);
        assert!(right[0] - 500. > (left[0] - 500.).abs());
        assert!(viewport::export_svg(&state).unwrap().contains("matrix("));

        // Entering and leaving group editing must not discard the group tilt.
        state.select_layer(Some(group.clone()));
        assert!(state.enter_selected_group());
        state.set_group_path(Vec::new());
        let after_exit = Frame::new(&state).get(&child).point(700., 250.);
        assert!((after_exit[0] - right[0]).abs() < 0.001);
        assert!((after_exit[1] - right[1]).abs() < 0.001);

        // Nested groups compose both tilts around the shared center.
        let before_outer = Frame::new(&state).get(&child).point(700., 300.);
        state.select_layer(Some(group.clone()));
        assert!(state.create_group_from_selection(crate::state::GroupMode::Normal));
        state.layers[0].rotation_x = 25.;
        let nested = Frame::new(&state);
        assert!(nested.active(&child));
        near(nested.get(&child).point(500., 250.), [500., 250.]);
        let combined = nested.get(&child).point(700., 300.);
        assert!((combined[0] - before_outer[0]).abs() > 1. || (combined[1] - before_outer[1]).abs() > 1.);
    }

    #[test]
    fn ungroup_bakes_tilt_into_children_and_round_trips() {
        let mut state = scene();
        state.layers.truncate(1);
        state.layers[0].position = [0.5, 0.5];
        let art = state.layers[0].id.clone();
        state.select_layer(Some(art.clone()));
        assert!(state.create_group_from_selection(crate::state::GroupMode::Normal));
        let group = state.layers[0].id.clone();
        state.layers[0].rotation_x = -20.;
        state.layers[0].rotation_y = 50.;
        let frame = Frame::new(&state);
        assert!(frame.active(&group));
        let before = frame.get(&art);
        let points = [[540., 310.], [720., 180.], [410., 420.]];
        let mapped: Vec<_> = points.iter().map(|p| before.point(p[0], p[1])).collect();
        assert!((mapped[0][0] - points[0][0]).abs() > 1. || (mapped[1][1] - points[1][1]).abs() > 1.);

        state.select_layer(Some(group));
        assert!(state.ungroup_selected());
        assert_eq!(state.layers.len(), 1);
        let after = Frame::new(&state).get(&art);
        for (p, expected) in points.iter().zip(mapped.iter()) {
            near(after.point(p[0], p[1]), *expected);
        }
        near(after.point(500., 250.), [500., 250.]);

        state.sync_project().unwrap();
        let mut reopened = EditorState::new(
            serde_json::from_slice(&serde_json::to_vec(&state.project).unwrap()).unwrap(),
            None,
        );
        let reloaded = Frame::new(&reopened).get(&art);
        for (p, expected) in points.iter().zip(mapped.iter()) {
            near(reloaded.point(p[0], p[1]), *expected);
        }
        reopened.select_layer(Some(art));
        assert_eq!(reopened.selected().unwrap().rotation_x, 0.);
    }
}
