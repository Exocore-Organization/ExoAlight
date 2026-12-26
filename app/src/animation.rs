//! Transform tracks share the legacy key list. A dedicated track overrides
//! just its own values. Removing its last key restores the combined track.
use crate::{
    state::{BorderShadowEasing, EditorState, Layer, TransformKeyframe},
    theme, widgets,
};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    #[default]
    All,
    X,
    Y,
    Z,
    Rotation,
    RotationX,
    RotationY,
    Scale,
    Skew,
}
const CHANNELS: [(Channel, &str); 9] = [
    (Channel::All, "All"),
    (Channel::X, "X"),
    (Channel::Y, "Y"),
    (Channel::Z, "Z"),
    (Channel::Rotation, "RotZ"),
    (Channel::RotationX, "RotX"),
    (Channel::RotationY, "RotY"),
    (Channel::Scale, "Size"),
    (Channel::Skew, "Skew"),
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Curve {
    Preset(BorderShadowEasing),
    Hold,
    Cubic([f32; 4]),
}
impl Curve {
    pub(crate) fn sample(self, t: f32) -> f32 {
        if t <= 0. {
            return 0.;
        }
        if t >= 1. {
            return 1.;
        }
        match self {
            Self::Preset(p) => p.sample(t),
            Self::Hold => 0.,
            Self::Cubic(points) => {
                let [a, b, c, d] = points.map(|v| f64::from(v.clamp(0., 1.)));
                exoalight_shared::easing::cubic_bezier(a, b, c, d, t.into()) as f32
            }
        }
    }
    fn handles(self) -> [f32; 4] {
        match self {
            Self::Cubic(points) => points,
            Self::Preset(BorderShadowEasing::EaseIn) => [0.42, 0., 1., 1.],
            Self::Preset(BorderShadowEasing::EaseOut) => [0., 0., 0.58, 1.],
            Self::Preset(BorderShadowEasing::EaseInOut) => [0.42, 0., 0.58, 1.],
            _ => [0.27, 0.27, 0.73, 0.73],
        }
    }
}

impl EditorState {
    pub(crate) fn fps(&self) -> f32 {
        let rate = self.project.frame_rate;
        rate.numerator.max(1) as f32 / rate.denominator.max(1) as f32
    }
}

impl Layer {
    pub(crate) fn sample_transform(&mut self, time: f32) {
        if self.transform_keyframes.is_empty() {
            return;
        }
        for (channel, _) in CHANNELS {
            let mut left: Option<&TransformKeyframe> = None;
            let mut right: Option<&TransformKeyframe> = None;
            for k in self
                .transform_keyframes
                .iter()
                .filter(|k| k.channel == channel)
            {
                if k.time_sec <= time && left.is_none_or(|l| l.time_sec < k.time_sec) {
                    left = Some(k)
                }
                if k.time_sec >= time && right.is_none_or(|r| r.time_sec > k.time_sec) {
                    right = Some(k)
                }
            }
            let Some(a) = left.or(right) else { continue };
            let b = right.unwrap_or(a);
            let t = if b.time_sec > a.time_sec {
                a.curve
                    .unwrap_or(Curve::Preset(self.transform_easing))
                    .sample((time - a.time_sec) / (b.time_sec - a.time_sec))
            } else {
                0.
            };
            let lerp = |x: f32, y: f32| x + (y - x) * t;
            let applies = |c| channel == Channel::All || channel == c;
            if applies(Channel::X) {
                self.position[0] = lerp(a.position[0], b.position[0]);
            }
            if applies(Channel::Y) {
                self.position[1] = lerp(a.position[1], b.position[1]);
            }
            if applies(Channel::Z) {
                self.z = lerp(a.z, b.z);
            }
            if applies(Channel::Rotation) {
                self.rotation = lerp(a.rotation, b.rotation);
            }
            if applies(Channel::RotationX) {
                self.rotation_x = lerp(a.rotation_x, b.rotation_x);
            }
            if applies(Channel::RotationY) {
                self.rotation_y = lerp(a.rotation_y, b.rotation_y);
            }
            if applies(Channel::Scale) {
                self.scale = std::array::from_fn(|i| lerp(a.scale[i], b.scale[i]));
                self.aspect_lock = a.aspect_lock;
            }
            if applies(Channel::Skew) {
                self.skew_x = lerp(a.skew_x, b.skew_x);
                self.skew_y = lerp(a.skew_y, b.skew_y);
            }
            if channel == Channel::All {
                self.shape.clone_from(&a.shape);
            }
        }
    }

    pub(crate) fn update_pose_keys(&mut self, time: f32, tolerance: f32) {
        // An override must not overwrite the value the combined track will
        // restore when the user removes the last key on the dedicated track.
        let mut overridden = [false; CHANNELS.len()];
        for key in &self.transform_keyframes {
            overridden[key.channel as usize] = true;
        }
        for key in &mut self.transform_keyframes {
            if (key.time_sec - time).abs() >= tolerance {
                continue;
            }
            let channel = key.channel;
            let applies = |c| channel == c || (channel == Channel::All && !overridden[c as usize]);
            if applies(Channel::X) {
                key.position[0] = self.position[0];
            }
            if applies(Channel::Y) {
                key.position[1] = self.position[1];
            }
            if applies(Channel::Rotation) {
                key.rotation = self.rotation;
            }
            if applies(Channel::RotationX) {
                key.rotation_x = self.rotation_x;
            }
            if applies(Channel::RotationY) {
                key.rotation_y = self.rotation_y;
            }
            if applies(Channel::Z) {
                key.z = self.z;
            }
            if applies(Channel::Scale) {
                key.scale = self.scale;
                key.aspect_lock = self.aspect_lock;
            }
            if applies(Channel::Skew) {
                key.skew_x = self.skew_x;
                key.skew_y = self.skew_y;
            }
        }
    }
}

pub fn track_picker(ui: &mut egui::Ui, state: &mut EditorState) {
    let p = theme::palette();
    let (strip, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 27.), Sense::hover());
    let w = strip.width() / CHANNELS.len() as f32;
    for (i, (c, name)) in CHANNELS.into_iter().enumerate() {
        let rect = Rect::from_min_size(strip.min + Vec2::new(w * i as f32, 0.), Vec2::new(w, 27.))
            .shrink(1.);
        let response = ui.interact(rect, ui.make_persistent_id(("channel", i)), Sense::click());
        if response.clicked() {
            if c != state.transform_channel && state.key_selection.is_some() {
                state.key_selection = Some(Default::default());
            }
            state.transform_channel = c;
            state.transform_subtab = match c {
                Channel::Rotation | Channel::RotationX | Channel::RotationY => {
                    state.rotation_axis = match c {
                        Channel::RotationX => 0,
                        Channel::RotationY => 1,
                        _ => 2,
                    };
                    crate::state::TransformSubTab::Rotation
                }
                Channel::Scale => crate::state::TransformSubTab::Scale,
                Channel::Skew => crate::state::TransformSubTab::Skew,
                _ => crate::state::TransformSubTab::Position,
            };
        }
        let active = c == state.transform_channel;
        if active || response.hovered() {
            ui.painter()
                .rect_filled(rect, 5., if active { p.accent_soft } else { p.surface });
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            name,
            theme::font_semibold(if w < 35. { 9. } else { 11. }),
            if active { p.accent } else { p.text },
        );
        if state
            .selected()
            .is_some_and(|l| l.transform_keyframes.iter().any(|k| k.channel == c))
        {
            ui.painter()
                .circle_filled(rect.center_bottom() - Vec2::Y * 2., 1.4, p.accent);
        }
    }
}

pub fn graph(ui: &mut egui::Ui, state: &mut EditorState) {
    let time = state.playhead_sec;
    let channel = state.transform_channel;
    let Some(layer) = state.selected() else {
        return;
    };
    use crate::state::InspectorTab;
    let tab = state.tab;
    let (count, default) = match tab {
        InspectorTab::ColorFill => (layer.color_keyframes.len(), BorderShadowEasing::Linear),
        InspectorTab::Blending => (layer.opacity_keyframes.len(), layer.opacity_easing),
        _ => (layer.transform_keyframes.len(), layer.transform_easing),
    };
    let key = |i: usize| match tab {
        InspectorTab::ColorFill => {
            let k = &layer.color_keyframes[i];
            (k.time_sec, k.curve)
        }
        InspectorTab::Blending => {
            let k = &layer.opacity_keyframes[i];
            (k.time_sec, k.curve)
        }
        _ => {
            let k = &layer.transform_keyframes[i];
            (k.time_sec, k.curve)
        }
    };
    let mut indices: Vec<_> = (0..count)
        .filter(|&i| {
            tab != InspectorTab::Transform || layer.transform_keyframes[i].channel == channel
        })
        .collect();
    indices.sort_by(|a, b| key(*a).0.total_cmp(&key(*b).0));
    indices.dedup_by(|a, b| key(*a).0 == key(*b).0);
    let p = theme::palette();
    let h = if tab == InspectorTab::Transform {
        (ui.clip_rect().height() - 46.).clamp(152., 280.)
    } else {
        ui.available_height().clamp(128., 280.)
    };
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let paint = ui.painter().clone();
    let side = |i: usize, right: bool| {
        let x = if right {
            area.right() - 18.
        } else {
            area.left() + 18.
        };
        Rect::from_center_size(
            Pos2::new(x, area.top() + (i as f32 + 0.5) * h / 4.),
            Vec2::new(36., (h / 4.).min(46.)),
        )
    };
    let back = widgets::transport_button(
        ui,
        side(0, false),
        widgets::Icon::ArrowLeft,
        18.,
        false,
        "Back to controls",
    );
    if back.clicked() {
        match tab {
            InspectorTab::Blending => state.blending_curve_open = false,
            InspectorTab::ColorFill => state.color_curve_open = false,
            _ => state.transform_curve_open = false,
        }
        return;
    }
    let graph = area.shrink2(Vec2::new(52., 16.));
    if indices.len() < 2 {
        paint.text(
            graph.center(),
            Align2::CENTER_CENTER,
            "Add two keys on\nthis track first",
            theme::font_medium(11.),
            p.text,
        );
        return;
    }
    let pos = indices
        .partition_point(|&i| key(i).0 <= time)
        .saturating_sub(1)
        .min(indices.len() - 2);
    let index = indices[pos];
    let from = key(index).0;
    let to = key(indices[pos + 1]).0;
    let initial = key(index).1.unwrap_or(Curve::Preset(default));
    let mut curve = initial;
    let mut jump = None;
    for (i, at) in [from, to].into_iter().enumerate() {
        let icon = if i == 0 {
            widgets::Icon::Start
        } else {
            widgets::Icon::End
        };
        if widgets::transport_button(
            ui,
            side(i + 1, false),
            icon,
            17.,
            false,
            if i == 0 { "Previous key" } else { "Next key" },
        )
        .clicked()
        {
            jump = Some(if i == 0 && time <= from && pos > 0 {
                key(indices[pos - 1]).0
            } else {
                at
            });
        }
    }
    let menu = widgets::transport_button(
        ui,
        side(3, false),
        widgets::Icon::More,
        18.,
        false,
        "Curve actions",
    );
    let mut copy = false;
    let mut paste_all = false;
    egui::Popup::menu(&menu).show(|ui| {
        if ui.button("Copy Curve").clicked() {
            copy = true;
            ui.close();
        }
        if let Some(saved) = state.curve_clipboard {
            if ui.button("Paste Curve").clicked() {
                curve = saved;
                ui.close();
            }
            if ui.button("Paste to all segments").clicked() {
                curve = saved;
                paste_all = true;
                ui.close();
            }
        }
        if ui.button("Hold").clicked() {
            curve = Curve::Hold;
            ui.close();
        }
    });
    let line = |r: Rect, curve: Curve, color: Color32, thickness: f32| {
        let steps = if r.width() < 50. { 16 } else { 80 };
        let points = (0..=steps)
            .map(|i| {
                let x = i as f32 / steps as f32;
                Pos2::new(
                    r.left() + x * r.width(),
                    r.bottom() - curve.sample(x) * r.height(),
                )
            })
            .collect();
        paint.add(egui::Shape::line(points, Stroke::new(thickness, color)));
    };
    for (i, (preset, name)) in [
        (Curve::Preset(BorderShadowEasing::Linear), "Linear"),
        (Curve::Cubic([0.42, 0., 1., 1.]), "Ease in"),
        (Curve::Cubic([0., 0., 0.58, 1.]), "Ease out"),
        (Curve::Cubic([0.42, 0., 0.58, 1.]), "Ease in and out"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = side(i, true);
        if ui
            .interact(r, ui.make_persistent_id(("preset", i)), Sense::click())
            .on_hover_text(name)
            .clicked()
        {
            curve = preset;
        }
        let active = curve == preset;
        let tile = Rect::from_center_size(r.center(), Vec2::splat(29.));
        paint.rect_filled(tile, 5., if active { p.accent_soft } else { p.panel });
        line(
            tile.shrink(5.),
            preset,
            if active { p.accent } else { p.text },
            1.6,
        );
    }
    paint.rect_filled(graph.expand(11.), 6., p.effect_card);
    for n in 0..=4 {
        let f = n as f32 / 4.;
        let stroke = Stroke::new(0.7, p.text_muted.gamma_multiply(0.35));
        paint.hline(graph.x_range(), graph.top() + graph.height() * f, stroke);
        paint.vline(graph.left() + graph.width() * f, graph.y_range(), stroke);
    }
    let point = |x: f32, y: f32| {
        Pos2::new(
            graph.left() + x * graph.width(),
            graph.bottom() - y * graph.height(),
        )
    };
    let mut knobs = curve.handles();
    for i in 0..2 {
        let a = 2 * i;
        let center = point(knobs[a], knobs[a + 1]);
        let r = ui.interact(
            Rect::from_center_size(center, Vec2::splat(30.)),
            ui.make_persistent_id(("knot", i)),
            Sense::drag(),
        );
        if r.dragged() && curve != Curve::Hold {
            if let Some(pos) = r.interact_pointer_pos() {
                knobs[a] = ((pos.x - graph.left()) / graph.width()).clamp(0., 1.);
                knobs[a + 1] = ((graph.bottom() - pos.y) / graph.height()).clamp(0., 1.);
                curve = Curve::Cubic(knobs);
            }
        }
    }
    let progress = ((time - from) / (to - from)).clamp(0., 1.);
    paint.vline(
        point(progress, 0.).x,
        graph.y_range(),
        Stroke::new(1., p.text_muted),
    );
    line(graph, curve, p.accent, 2.5);
    if curve != Curve::Hold {
        for i in 0..2 {
            let start = point(i as f32, i as f32);
            let end = point(knobs[2 * i], knobs[2 * i + 1]);
            paint.line_segment([start, end], Stroke::new(1.5, p.text));
            paint.circle_filled(start, 3., p.accent);
            paint.circle_filled(end, 7., Color32::WHITE);
            paint.circle_stroke(end, 7., Stroke::new(1., p.ink));
        }
    }
    if copy {
        state.curve_clipboard = Some(curve);
    }
    if let Some(t) = jump {
        state.playing = false;
        state.seek(t);
    }
    if curve != initial || paste_all {
        let before = state.edit_snapshot(ui);
        let layer = state.selected_mut().unwrap();
        for &i in &indices[..indices.len() - 1] {
            if paste_all || i == index {
                match tab {
                    InspectorTab::Blending => layer.opacity_keyframes[i].curve = Some(curve),
                    InspectorTab::ColorFill => layer.color_keyframes[i].curve = Some(curve),
                    _ => layer.transform_keyframes[i].curve = Some(curve),
                }
            }
        }
        state.record_edit(ui, before);
        state.seek(time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inspector, state::LayerKind};
    use exoalight_shared::project::{FrameRate, Project};

    #[test]
    fn independent_null_tracks_hold_and_reopen_with_per_segment_curves() {
        let mut p = Project::new(
            "channel",
            "Tracks",
            720,
            720,
            FrameRate {
                numerator: 60,
                denominator: 1,
            },
        );
        p.duration_frames = 300;
        let mut s = EditorState::new(p, None);
        s.add_layer(LayerKind::Null, "Null", "Null", Color32::WHITE);
        for (channel, time, val) in [
            (Channel::X, 0., 0.1),
            (Channel::X, 2., 0.9),
            (Channel::Z, 0.5, 100.),
            (Channel::Z, 1., 300.),
            (Channel::Z, 3., 900.),
            (Channel::Rotation, 2., 42.),
        ] {
            s.transform_channel = channel;
            s.seek(time);
            let l = s.selected_mut().unwrap();
            match channel {
                Channel::X => l.position[0] = val,
                Channel::Z => l.z = val,
                _ => l.rotation = val,
            }
            inspector::keyframe(&mut s);
        }
        let curve = Curve::Cubic([0., 0., 0., 1.]);
        assert_eq!(curve.sample(0.), 0.);
        assert_eq!(curve.sample(1.), 1.);
        assert!((curve.sample(0.125) - 0.5).abs() < 0.001);
        s.layers[0].transform_keyframes[0].curve = Some(curve);
        s.layers[0].transform_keyframes[1].curve = Some(Curve::Hold);
        s.sync_project().unwrap();
        let mut s = EditorState::new(
            serde_json::from_slice(&serde_json::to_vec(&s.project).unwrap()).unwrap(),
            None,
        );
        s.seek(0.25);
        assert!((s.layers[0].position[0] - 0.5).abs() < 0.001);
        assert_eq!(s.layers[0].rotation, 42.);
        s.seek(0.75);
        assert_eq!(s.layers[0].z, 100.);
        s.seek(1.);
        assert_eq!(s.layers[0].z, 300.);
        s.seek(2.);
        assert_eq!(s.layers[0].z, 600.);
        assert_eq!(s.layers[0].position[0], 0.9);
        s.seek(4.);
        assert_eq!(s.layers[0].z, 900.);
    }

    #[test]
    fn rotation_axis_channels_key_and_sample_independently() {
        let mut p = Project::new(
            "rotation",
            "Rotation",
            720,
            720,
            FrameRate {
                numerator: 60,
                denominator: 1,
            },
        );
        p.duration_frames = 300;
        let mut s = EditorState::new(p, None);
        s.add_layer(LayerKind::Shape, "Box", "Rectangle", Color32::WHITE);
        {
            let l = s.selected_mut().unwrap();
            l.rotation = 10.;
            l.rotation_x = 0.;
            l.rotation_y = 0.;
        }
        s.transform_channel = Channel::All;
        inspector::keyframe(&mut s);
        s.transform_channel = Channel::RotationX;
        inspector::keyframe(&mut s);
        s.transform_channel = Channel::RotationY;
        inspector::keyframe(&mut s);

        s.transform_channel = Channel::RotationX;
        s.seek(2.);
        {
            let l = s.selected_mut().unwrap();
            l.rotation_x = 40.;
            l.rotation = 99.;
            l.rotation_y = 77.;
        }
        inspector::keyframe(&mut s);
        s.transform_channel = Channel::RotationY;
        {
            let l = s.selected_mut().unwrap();
            l.rotation_y = 30.;
        }
        inspector::keyframe(&mut s);

        // Sampling combines the combined track with independent X and Y
        // tracks without overwriting the unrelated rotation fields.
        s.seek(2.);
        let layer = s.selected().unwrap();
        assert_eq!(layer.rotation, 10.);
        assert_eq!(layer.rotation_x, 40.);
        assert_eq!(layer.rotation_y, 30.);
        s.seek(1.);
        let layer = s.selected().unwrap();
        assert_eq!(layer.rotation, 10.);
        assert!((layer.rotation_x - 20.).abs() < 0.001);
        assert!((layer.rotation_y - 15.).abs() < 0.001);

        // Editing while parked on a RotX key updates only that channel's
        // stored value, leaving its unused fields untouched.
        let mut layer = s.layers.remove(0);
        layer.rotation_x = 55.;
        layer.rotation_y = 33.;
        layer.rotation = 123.;
        layer.update_pose_keys(2., 0.5 / 60.);
        let key = layer
            .transform_keyframes
            .iter()
            .find(|k| k.channel == Channel::RotationX && (k.time_sec - 2.).abs() < 0.001)
            .unwrap();
        assert_eq!(key.rotation_x, 55.);
        assert_eq!(key.rotation_y, 77.);
        assert_eq!(key.rotation, 99.);

        s.layers.push(layer);
        s.sync_project().unwrap();
        let mut reopened = EditorState::new(
            serde_json::from_slice(&serde_json::to_vec(&s.project).unwrap()).unwrap(),
            None,
        );
        reopened.seek(1.);
        let layer = &reopened.layers[0];
        assert_eq!(layer.rotation, 10.);
        assert!((layer.rotation_x - 27.5).abs() < 0.001);
        // The RotY key at the same time was also edited to 33; its own track
        // interpolates from 0 to 33 while the unrelated RotX stored fields stay.
        assert!((layer.rotation_y - 16.5).abs() < 0.001);
    }
}
