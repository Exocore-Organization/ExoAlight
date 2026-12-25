//! Small CPU effects evaluated identically when scrubbing, rendering and exporting.
use crate::{
    state::{EditorState, Layer},
    theme, widgets,
};
use eframe::egui::{self, Color32, Vec2};
use exoalight_shared::effects::EffectParam;
use exoalight_shared::project::{Effect, Interpolation, Keyframe};

pub fn key(effect: &Effect) -> &str {
    effect
        .effect_type
        .strip_prefix("absent.")
        .unwrap_or(&effect.effect_type)
}

pub fn active<'a>(layer: &'a Layer, name: &str) -> Option<&'a Effect> {
    layer
        .effects
        .iter()
        .find(|e| e.enabled && e.strength > 0. && key(e) == name)
}

pub fn value(e: &Effect, id: &str, frame: f32, default: f32) -> f32 {
    let base = e
        .parameters
        .get(id)
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_bool().map(|v| if v { 1. } else { 0. }))
        })
        .map_or(default, |v| v as f32);
    let Some(keys) = e.keyframes.get(id).filter(|keys| !keys.is_empty()) else {
        return base;
    };
    let next = keys.partition_point(|k| k.frame as f32 <= frame);
    let a = &keys[next.saturating_sub(1)];
    let from = a.value.as_f64().map_or(base, |v| v as f32);
    let Some(b) = keys.get(next) else { return from };
    if a.frame >= b.frame || a.interpolation == Interpolation::Hold {
        return from;
    }
    let to = b.value.as_f64().map_or(from, |v| v as f32);
    let t = ((frame - a.frame as f32) / (b.frame - a.frame) as f32).clamp(0., 1.);
    let t = if a.interpolation == Interpolation::Bezier {
        t * t * (3. - 2. * t)
    } else {
        t
    };
    from + (to - from) * t
}

pub fn frame(state: &EditorState, layer: &Layer) -> f32 {
    ((state.playhead_sec - layer.start_sec) * state.fps()).max(0.)
}

/// Parameter keys are relative to the layer start, including when the clip
/// has been dragged to a non-frame-aligned position.
pub struct ParameterTime {
    pub frame: i64,
    pub jump: Option<u64>,
}

fn number(
    ui: &mut egui::Ui,
    e: &mut Effect,
    time: &mut ParameterTime,
    id: &str,
    label: &str,
    default: f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    let frame = time.frame.max(0) as u64;
    let mut v = value(e, id, frame as f32, default);
    let mut changed = false;
    let has = e
        .keyframes
        .get(id)
        .is_some_and(|ks| ks.iter().any(|k| k.frame == frame));
    ui.horizontal_wrapped(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.), egui::Sense::hover());
        let key = widgets::transport_button(
            ui,
            rect,
            widgets::Icon::Keyframe,
            16.,
            has,
            "Toggle parameter key",
        )
        .clicked();
        ui.label(egui::RichText::new(label).size(11.));
        let step = ((*range.end() - *range.start()) / 300.).clamp(0.001, 1.);
        let edit = ui
            .add(
                egui::DragValue::new(&mut v)
                    .range(range)
                    .speed(step)
                    .max_decimals(3),
            )
            .changed();
        if let Some(keys) = e.keyframes.get(id).filter(|ks| !ks.is_empty()) {
            let previous = keys.iter().rev().find(|k| (k.frame as i64) < time.frame);
            let next = keys.iter().find(|k| (k.frame as i64) > time.frame);
            for (target, back) in [(previous, true), (next, false)] {
                if let Some(k) = target {
                    let label = if back {
                        format!("‹ {}f", k.frame)
                    } else {
                        format!("{}f ›", k.frame)
                    };
                    let button = egui::Button::new(egui::RichText::new(label).size(11.))
                        .min_size(Vec2::new(40., 28.));
                    if ui
                        .add(button)
                        .on_hover_text(if back {
                            "Previous parameter key"
                        } else {
                            "Next parameter key"
                        })
                        .clicked()
                    {
                        time.jump = Some(k.frame);
                    }
                }
            }
        }
        if key || edit {
            edit_number(e, id, frame, v, key);
            changed = true;
        }
    });
    changed
}

pub fn edit_number(e: &mut Effect, id: &str, frame: u64, v: f32, key: bool) {
    let has = e
        .keyframes
        .get(id)
        .is_some_and(|ks| ks.iter().any(|k| k.frame == frame));
    let animated = e.keyframes.get(id).is_some_and(|k| !k.is_empty());
    if key || animated {
        let keys = e.keyframes.entry(id.into()).or_default();
        if key && has {
            keys.retain(|k| k.frame != frame);
            if keys.is_empty() {
                e.parameters.insert(id.into(), v.into());
                e.keyframes.remove(id);
            }
        } else if let Some(k) = keys.iter_mut().find(|k| k.frame == frame) {
            k.value = v.into();
        } else {
            keys.push(Keyframe {
                frame,
                value: v.into(),
                interpolation: Interpolation::Linear,
            });
            keys.sort_by_key(|k| k.frame);
        }
    } else {
        e.parameters.insert(id.into(), v.into());
    }
}

fn choice(
    ui: &mut egui::Ui,
    e: &mut Effect,
    id: &str,
    title: &str,
    options: &[&str],
    default: usize,
) -> bool {
    let old = e
        .parameters
        .get(id)
        .and_then(|v| v.as_u64())
        .unwrap_or(default as u64) as usize;
    let mut index = old.min(options.len() - 1);
    ui.horizontal_wrapped(|ui| {
        ui.small(title);
        egui::ComboBox::from_id_salt(id)
            .selected_text(options[index])
            .width(77.)
            .show_ui(ui, |ui| {
                for (i, v) in options.iter().enumerate() {
                    ui.selectable_value(&mut index, i, *v);
                }
            });
    });
    if index != old {
        e.parameters.insert(id.into(), index.into());
        true
    } else {
        false
    }
}

pub fn controls(
    ui: &mut egui::Ui,
    e: &mut Effect,
    time: &mut ParameterTime,
    params: &[EffectParam],
) -> bool {
    let mut changed = false;
    let mut slider = |ui: &mut egui::Ui,
                      e: &mut Effect,
                      id: &str,
                      label: &str,
                      d: f32,
                      range: std::ops::RangeInclusive<f32>| {
        ui.push_id(id, |ui| number(ui, e, time, id, label, d, range))
            .inner
    };
    match key(e) {
        "scaleassist" => {
            changed |= choice(ui, e, "axis", "Axis", &["X", "Y", "X,Y", "X,-Y"], 3);
            changed |= slider(ui, e, "scale", "Scale", 1., 0.01..=4.);
            changed |= slider(ui, e, "damp", "Damping", 1., 0.0..=3.);
        }
        "parenthelper" => {
            for (mode, weight, title) in [
                ("rotateMode", "rotateWeight", "Rotation"),
                ("scaleMode", "scaleWeight", "Scale"),
            ] {
                changed |= choice(ui, e, mode, title, &["Normal", "Locked", "Weighted"], 0);
                if value(e, mode, 0., 0.) == 2. {
                    changed |= slider(ui, e, weight, "Weight", 1., -10.0..=10.);
                }
            }
            let mut follow = e
                .parameters
                .get("followPosition")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if ui.checkbox(&mut follow, "Follow position").changed() {
                e.parameters.insert("followPosition".into(), follow.into());
                changed = true;
            }
        }
        "particles" => {
            changed |= slider(ui, e, "rate", "Rate", 40., 1.0..=200.);
            changed |= slider(ui, e, "speed", "Speed", 30., 0.0..=400.);
            changed |= slider(ui, e, "wind", "Wind", 0., -300.0..=300.);
            changed |= slider(ui, e, "gravity", "Gravity", 300., -500.0..=500.);
            changed |= slider(ui, e, "size", "Size", 1., 0.1..=5.);
            changed |= slider(ui, e, "seed", "Seed", 0., 0.0..=100.);
        }
        "turbulentdisplace" => {
            changed |= slider(ui, e, "strength", "Amount", 0.25, 0.0..=1.);
            changed |= slider(ui, e, "scale", "Scale", 1., 0.1..=5.);
            changed |= slider(ui, e, "evolution", "Evolution", 0., -10.0..=10.);
            changed |= slider(ui, e, "seed", "Seed", 0., 0.0..=100.);
        }
        _ => {
            let note = if key(e) == "boxblur" {
                "Preview on shapes, text and drawings"
            } else if key(e) == "fade" {
                "Fade times in seconds"
            } else if is_color(key(e)) {
                "Preview on solid fills"
            } else {
                "Settings only · no preview"
            };
            ui.colored_label(theme::palette().effect_text_muted, note);
            for param in params.iter().filter(|p| !p.hidden) {
                changed |= ui
                    .push_id(&param.id, |ui| parameter(ui, e, time, param))
                    .inner;
            }
        }
    }
    changed
}

pub(crate) fn parameter(
    ui: &mut egui::Ui,
    e: &mut Effect,
    time: &mut ParameterTime,
    p: &EffectParam,
) -> bool {
    if let Some((name, visible)) = &p.show_when {
        if let Some(v) = e
            .parameters
            .get(name)
            .and_then(|v| v.as_i64().or_else(|| v.as_bool().map(i64::from)))
        {
            if !visible.contains(&v) {
                return false;
            }
        }
    }
    let mut current = e.parameters.get(&p.id).unwrap_or(&p.default).clone();
    let changed = match p.kind.as_str() {
        "float" | "angle" => {
            return number(
                ui,
                e,
                time,
                &p.id,
                &p.label,
                p.default.as_f64().unwrap_or_default() as f32,
                p.min..=p.max,
            )
        }
        "choice" if !p.options.is_empty() => {
            let options: Vec<_> = p.options.iter().map(String::as_str).collect();
            return choice(
                ui,
                e,
                &p.id,
                &p.label,
                &options,
                p.default.as_u64().unwrap_or(0) as usize,
            );
        }
        "switch" => {
            let mut on = current
                .as_bool()
                .unwrap_or_else(|| current.as_f64().unwrap_or_default() != 0.);
            let edited = ui.checkbox(&mut on, &p.label).changed();
            current = on.into();
            edited
        }
        "color" => {
            let Some(hex) = current.as_str().and_then(|v| v.strip_prefix('#')) else {
                return false;
            };
            let Ok(mut argb) = u32::from_str_radix(hex, 16) else {
                return false;
            };
            if hex.len() == 6 {
                argb |= 0xff000000;
            }
            let [a, r, g, b] = argb.to_be_bytes();
            let mut rgba = [r, g, b, a];
            let edited = ui
                .horizontal_wrapped(|ui| {
                    ui.small(&p.label);
                    ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed()
                })
                .inner;
            let [r, g, b, a] = rgba;
            current = format!("#{a:02x}{r:02x}{g:02x}{b:02x}").into();
            edited
        }
        "text" => {
            ui.small(&p.label);
            let mut text = current.as_str().unwrap_or_default().to_owned();
            let edited = ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width()))
                .changed();
            current = text.into();
            edited
        }
        "point" | "wheel" => {
            let Some(values) = current.as_array_mut() else {
                return false;
            };
            let mut edited = false;
            ui.horizontal_wrapped(|ui| {
                ui.small(&p.label);
                for component in values {
                    let mut v = component.as_f64().unwrap_or_default();
                    if ui
                        .add(egui::DragValue::new(&mut v).speed(p.step.max(0.001)))
                        .changed()
                    {
                        *component = v.into();
                        edited = true;
                    }
                }
            });
            edited
        }
        _ => false,
    };
    if changed {
        e.parameters.insert(p.id.clone(), current);
    }
    changed
}

pub(crate) fn is_color(key: &str) -> bool {
    matches!(
        key,
        "brightnesscontrast"
            | "exposure"
            | "invert"
            | "saturationvibrance"
            | "hueshift"
            | "posterize"
    )
}

// Apply the bundled color equations in straight sRGB before layer opacity.
// Keep the layer's original fill intact for edits, reordering and undo.
pub fn fill(layer: &Layer, frame: f32) -> [u8; 4] {
    if layer.fill_mode != crate::state::FillMode::Solid
        || !matches!(
            layer.kind,
            crate::state::LayerKind::Shape | crate::state::LayerKind::Text
        )
    {
        return layer.color;
    }
    let mut rgba = layer.color.map(|v| v as f32 / 255.);
    for e in layer
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0. && is_color(key(e)))
    {
        let [r, g, b, alpha] = rgba;
        let rgb = [r, g, b];
        let mut a = alpha;
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        let get = |id, d| value(e, id, frame, d);
        let next = match key(e) {
            "brightnesscontrast" => {
                let contrast = get("contrast", 0.3);
                let brightness = get("brightness", 0.1);
                let keep = get("style", 0.) > 0.5;
                rgb.map(|v| v + brightness + contrast * ((if keep { luma } else { v }) - 0.5))
            }
            "exposure" => {
                let gamma = get("gamma", 1.).max(0.001);
                let offset = get("offset", 0.);
                let gain = get("stops", 0.7).exp2();
                rgb.map(|v| (v + offset).max(0.).powf(1. / gamma) * gain)
            }
            "invert" => {
                let amount = get("amount", 1.);
                if get("invert_alpha", 0.) == 1. {
                    a = 1. - alpha;
                }
                std::array::from_fn(|i| {
                    rgb[i] + (1. - 2. * rgb[i]) * amount * get(["red", "green", "blue"][i], 1.)
                })
            }
            "saturationvibrance" | "hueshift" => {
                let u = -0.14713 * r - 0.28886 * g + 0.436 * b;
                let v = 0.615 * r - 0.51499 * g - 0.10001 * b;
                if key(e) == "hueshift" {
                    let (sin, cos) = (-get("hue", 0.)).to_radians().sin_cos();
                    let (u, v) = (u * cos - v * sin, u * sin + v * cos);
                    [
                        luma + 1.13983 * v,
                        luma - 0.39465 * u - 0.5806 * v,
                        luma + 2.03211 * u,
                    ]
                } else {
                    let gain = 1.
                        + (get("vibrance", 1.) - 1.).clamp(-1., 1.)
                            * (1. - 2.52 * u.hypot(v)).max(0.);
                    let sat = (get("saturation", 0.) + 1.).max(0.);
                    rgb.map(|c| luma + (c - luma) * gain * sat)
                }
            }
            "posterize" => {
                let style = get("style", 0.) > 0.5;
                let n = get("levels", 10.);
                let offset = get("offset", 0.) + if style { 0.0075 * n + 0.057 } else { 0. };
                if style && n <= 0. {
                    [0.; 3]
                } else {
                    let n = if style { n } else { n.max(1.) };
                    rgb.map(|v| ((v * n + offset).floor() - offset) / n)
                }
            }
            _ => continue,
        };
        let target = [next[0], next[1], next[2], a];
        for i in 0..4 {
            rgba[i] += (target[i].clamp(0., 1.) - rgba[i]) * e.strength.clamp(0., 1.);
        }
    }
    rgba.map(|v| (v * 255.).round() as u8)
}

pub fn stretch(e: &Effect, frame: f32) -> [f32; 2] {
    let a = value(e, "scale", frame, 1.).clamp(0.01, 1000.);
    let damping = value(e, "damp", frame, 1.).clamp(0., 10.);
    let axes = match value(e, "axis", frame, 3.) as i32 {
        0 => [a, 1.],
        1 => [1., a],
        2 => [a, a],
        _ => [a, 1. / (1. + (a - 1.) * damping).max(0.01)],
    };
    axes.map(|v| 1. + (v - 1.) * e.strength.clamp(0., 1.))
}

pub fn inheritance(l: &Layer, frame: f32, lock: bool) -> [f32; 3] {
    let mut result = [1., if lock { 0. } else { 1. }, 1.];
    if let Some(e) = active(l, "parenthelper") {
        let mix = e.strength.clamp(0., 1.);
        for (i, mode, weight) in [
            (1, "rotateMode", "rotateWeight"),
            (2, "scaleMode", "scaleWeight"),
        ] {
            if i == 1 && lock {
                continue;
            }
            let weight = match value(e, mode, frame, 0.) as i32 {
                1 => 0.,
                2 => value(e, weight, frame, 1.).clamp(-10., 10.),
                _ => 1.,
            };
            result[i] += mix * (weight - 1.);
        }
        if e.parameters.get("followPosition").and_then(|v| v.as_bool()) == Some(false) {
            result[0] -= mix;
        }
    }
    result
}

#[derive(Clone, Copy)]
pub struct Particle {
    pub uv: Vec2,
    pub radius: f32,
    pub color: Color32,
}
pub fn particles(e: &Effect, frame: f32, seconds: f32) -> Vec<Particle> {
    let n = (value(e, "rate", frame, 40.) * 2.).clamp(1., 400.) as usize;
    let mut seed = value(e, "seed", frame, 0.).to_bits() ^ 0x9e3779b9;
    let mut rand = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    let wind = value(e, "wind", frame, 0.) / 500.;
    let speed = value(e, "speed", frame, 30.) / 500.;
    let gravity = value(e, "gravity", frame, 300.) / 2000.;
    let size = value(e, "size", frame, 1.).clamp(0.1, 5.);
    (0..n)
        .map(|_| {
            let t = (seconds + rand() * 3.).rem_euclid(3.);
            let x = (rand() + wind * t + 0.02 * (t * 2. + rand() * 6.).sin()).rem_euclid(1.);
            let y = (rand() + speed * t + gravity * t * t).rem_euclid(1.);
            let radius = (0.001 + rand() * 0.005) * size;
            let fade = (t * (3. - t)).clamp(0., 1.) * e.strength.clamp(0., 1.);
            Particle {
                uv: Vec2::new(x - 0.5, y - 0.5),
                radius,
                color: Color32::from_white_alpha((255. * fade) as u8),
            }
        })
        .collect()
}
