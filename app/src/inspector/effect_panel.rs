//! Fixed effect header with independently scrolling controls, in both workspace layouts.
use super::*;
use crate::motion_effects as fx;
use exoalight_shared::{effects::EffectParam, project::Interpolation};

#[derive(Default)]
pub(crate) struct Selection {
    effect: String,
    param: String,
    hint_until: f64,
}

const ORIENTATION: [&str; 3] = ["orientX", "orientY", "orientZ"];
const ROTATION: [&str; 3] = ["rotX", "rotY", "rotZ"];

fn section_title(s: &str) -> &str {
    match s {
        "light" => "Light Source",
        "texture" => "Texture Mapping",
        "ray" => "Ray Marching",
        "colorblend" => "Color Blend",
        "advanced" => "Advanced",
        "back" => "Back",
        "palette" => "Palette",
        "transform" => "Transform",
        "range" => "Range",
        "roughness" => "Roughness",
        "randomization" => "Randomization",
        "easing" => "Easing",
        "random" => "Random",
        "visual" => "Visual",
        _ => s,
    }
}

fn parameters(params: &[EffectParam], e: &Effect) -> Vec<EffectParam> {
    let pyramid = fx::key(e) == "pyramid";
    let mut list = vec![];
    for p in params.iter().filter(|p| !p.hidden) {
        if pyramid && matches!(p.id.as_str(), "alight" | "alZ" | "alLight") {
            continue;
        }
        if !(pyramid && (p.section.is_some() || p.id == "alElev")) {
            if let Some((id, values)) = &p.show_when {
                if let Some(v) = e.parameters.get(id).and_then(|v| {
                    v.as_f64()
                        .map(|v| v as i64)
                        .or_else(|| v.as_bool().map(i64::from))
                }) {
                    if !values.contains(&v) {
                        continue;
                    }
                }
            }
        }
        let mut p = p.clone();
        if pyramid {
            match p.id.as_str() {
                "rotX" => {
                    let mut orientation = p.clone();
                    orientation.id = "orientX".into();
                    orientation.label = "Orientation".into();
                    orientation.default = 0.into();
                    list.push(orientation);
                    p.label = "Rotation".into();
                }
                "rotY" | "rotZ" => continue,
                "scale" => {
                    p.label = "Size".into();
                    p.step = 0.001;
                }
                "shine" => {
                    p.label = "Specularity".into();
                    p.step = 0.001;
                }
                "lightColor" => p.label = "Color".into(),
                "alElev" => {
                    p.section = Some("light".into());
                    p.label = "Elevation".into();
                    p.step = 0.1;
                }
                "texMirror" => {
                    let mut squeeze = p.clone();
                    squeeze.id = "squeeze".into();
                    squeeze.kind = "float".into();
                    squeeze.default = 0.into();
                    squeeze.min = -0.95;
                    squeeze.max = 0.95;
                    squeeze.label = "Squeeze".into();
                    squeeze.step = 0.01;
                    list.push(p);
                    list.push(squeeze);
                    continue;
                }
                _ => {}
            }
        }
        list.push(p);
    }
    if fx::key(e) == "parenthelper" {
        if let Some(mut follow) = list.first().cloned() {
            follow.id = "followPosition".into();
            follow.kind = "switch".into();
            follow.label = "Follow Position".into();
            follow.default = true.into();
            list.push(follow);
        }
    }
    if pyramid {
        let order = [
            "orientX",
            "rotX",
            "scale",
            "base",
            "height",
            "position",
            "perspective",
            "shine",
            "ambient",
            "lightColor",
            "light",
            "shading",
            "lighting",
            "lightHeight",
            "glossiness",
            "alElev",
            "texMirror",
            "squeeze",
            "texRepeatX",
            "texRepeatY",
        ];
        list.sort_by_key(|p| {
            order
                .iter()
                .position(|id| *id == p.id)
                .unwrap_or(order.len())
        });
        let Some(mut p) = list.iter().find(|p| p.id == "scale").cloned() else {
            return list;
        };
        p.id = "precision".into();
        p.label = "Precision".into();
        p.section = Some("ray".into());
        p.min = 10.;
        p.max = 120.;
        p.default = 60.into();
        p.step = 1.;
        p.slider = Some((10., 120.));
        list.push(p);
    }
    list
}

fn arrow(ui: &egui::Ui, r: Rect, open: bool) {
    let v = |x, y| r.center() + Vec2::new(x, y);
    let points = if open {
        vec![v(-6., -3.), v(6., -3.), v(0., 5.)]
    } else {
        vec![v(-3., -6.), v(-3., 6.), v(5., 0.)]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        theme::palette().text,
        Stroke::NONE,
    ));
}
fn note(ui: &mut egui::Ui, text: &str) {
    let p = theme::palette();
    let galley = ui.painter().layout(
        text.into(),
        theme::font_regular(11.),
        p.text_muted,
        (ui.available_width() - 34.).max(42.),
    );
    let (r, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), galley.size().y + 16.),
        Sense::hover(),
    );
    let center = r.min + Vec2::splat(14.);
    ui.painter()
        .circle_stroke(center, 8., Stroke::new(1., p.text));
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        "i",
        theme::font_medium(12.),
        p.text,
    );
    ui.painter()
        .galley(r.min + Vec2::new(28., 7.), galley, p.text_muted);
}

fn numeric(
    ui: &mut egui::Ui,
    e: &mut Effect,
    param: &EffectParam,
    sel: &mut Selection,
    time: &mut fx::ParameterTime,
) -> bool {
    let p = theme::palette();
    let axes = match param.id.as_str() {
        "orientX" => Some((ORIENTATION, ["α", "β", "γ"])),
        "rotX" if fx::key(e) == "pyramid" => Some((ROTATION, ["X", "Y", "Z"])),
        _ => None,
    };
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.), Sense::hover());
    let r = r.shrink2(Vec2::new(3., 5.));
    let mut name = r;
    name.max.x = r.left() + (r.width() * 0.28).clamp(50., 82.);
    let mut field = r;
    field.min.x = r.right()
        - if axes.is_some() {
            (r.width() * 0.41).min(111.)
        } else {
            (r.width() * 0.23).clamp(46., 67.)
        };
    let track = Rect::from_min_max(
        name.right_top() + Vec2::X * 4.,
        field.left_bottom() - Vec2::X * 4.,
    );
    let active =
        sel.param == param.id || axes.is_some_and(|(ids, _)| ids.contains(&sel.param.as_str()));
    let id = ui.make_persistent_id(&param.id);
    let label = ui.interact(name, id.with("name"), Sense::click());
    if label.clicked() {
        sel.param = param.id.clone();
        if axes.is_some() {
            sel.hint_until = ui.input(|i| i.time) + 2.;
        }
    }
    ui.painter()
        .rect_filled(name, 4., if active { p.input_bg } else { p.surface });
    let text = ui.painter().layout(
        param.label.clone(),
        theme::font_regular((name.width() / 6.5).clamp(9., 12.)),
        if active { p.accent } else { p.text },
        name.width() - 2.,
    );
    ui.painter_at(name)
        .galley(name.center() - text.size() * 0.5, text, p.text);
    let frame = time.frame.max(0) as u64;
    let mut value_id = param.id.clone();
    if let Some((ids, labels)) = axes {
        for i in 0..3 {
            let width = field.width() / 3.;
            let cell = Rect::from_min_size(
                field.min + Vec2::X * (width * i as f32),
                Vec2::new(width, field.height()),
            )
            .shrink(1.);
            if ui.interact(cell, id.with(i), Sense::click()).clicked() {
                sel.param = ids[i].into();
            }
            let on = sel.param == ids[i];
            if on {
                value_id = sel.param.clone();
            }
            ui.painter()
                .rect_filled(cell, 4., if on { p.input_bg } else { p.card });
            ui.painter().text(
                cell.center() - Vec2::Y * 6.,
                Align2::CENTER_CENTER,
                format!("{:.0}", fx::value(e, ids[i], frame as f32, 0.)),
                theme::font_regular(if width < 29. { 10. } else { 13. }),
                if on { p.accent } else { p.text },
            );
            ui.painter().text(
                cell.center() + Vec2::Y * 11.,
                Align2::CENTER_CENTER,
                labels[i],
                theme::font_regular(10.),
                p.text_muted,
            );
        }
    }
    let factor = if param.percent
        || (fx::key(e) == "pyramid" && matches!(param.id.as_str(), "scale" | "shine"))
    {
        100.
    } else {
        1.
    };
    let old = fx::value(
        e,
        &value_id,
        frame as f32,
        param.default.as_f64().unwrap_or_default() as f32,
    );
    let mut v = old * factor;
    let step = (param.step * factor).max(0.0001);
    let min = (param.min * factor).max(-1e8);
    let max = (param.max * factor).min(1e8);
    let resp = ui.interact(track, id.with("track"), Sense::click_and_drag());
    let paint = ui.painter_at(track.expand(2.));
    // Preserve vertical swipes that begin on the ruler. Lock the gesture
    // direction at the drag threshold so scrolling cannot add a key.
    let lock = id.with("vertical");
    if resp.drag_started() {
        let delta = resp.total_drag_delta().unwrap_or_default();
        ui.data_mut(|d| d.insert_temp(lock, delta.y.abs() > delta.x.abs()));
    }
    let vertical = resp.dragged() && ui.data(|d| d.get_temp::<bool>(lock)).unwrap_or(false);
    if vertical {
        sel.hint_until = 0.;
        ui.scroll_with_delta_animation(
            Vec2::Y * resp.drag_delta().y,
            egui::style::ScrollAnimation::none(),
        );
    }
    if resp.clicked() || (resp.dragged() && !vertical) {
        sel.param = value_id.clone();
    }
    if let Some((lo, hi)) = param.slider {
        let lo = lo * factor;
        let hi = hi * factor;
        let a = track.left_center() + Vec2::X * 6.;
        let b = track.right_center() - Vec2::X * 6.;
        if let Some(pos) = resp.interact_pointer_pos() {
            v = egui::remap_clamp(pos.x, a.x..=b.x, lo..=hi);
        }
        let knob = a.lerp(b, ((v - lo) / (hi - lo)).clamp(0., 1.));
        paint.line_segment([a, b], Stroke::new(2., p.text_muted));
        paint.line_segment([a, knob], Stroke::new(2., p.accent));
        paint.circle_filled(knob, 7., p.text);
    } else {
        let speed = if param.drag > 0. {
            param.drag * factor
        } else if axes.is_some() {
            0.5
        } else {
            step
        };
        if resp.dragged() && !vertical {
            v -= resp.drag_delta().x * speed;
        }
        let n = (track.width() / 10.).ceil() as i32;
        for i in -n..=n {
            let x = track.center().x + i as f32 * 5. + (v / speed).rem_euclid(5.);
            let dy = if i % 5 == 0 { 21. } else { 17. };
            paint.vline(
                x,
                track.center().y - dy..=track.center().y + dy,
                Stroke::new(1., p.text_muted.gamma_multiply(0.52)),
            );
        }
        paint.vline(
            track.center().x,
            track.y_range(),
            Stroke::new(1.3, p.accent),
        );
    }
    let mut changed = !vertical && (resp.dragged() || (param.slider.is_some() && resp.clicked()));
    if axes.is_none() {
        ui.painter().rect_filled(field, 4., p.card);
        let suffix = if param.percent { "%" } else { &param.unit };
        let decimals = (-step.log10()).round().clamp(0., 4.) as usize;
        let edit = ui.put(
            field,
            egui::DragValue::new(&mut v)
                .speed(step)
                .range(min..=max)
                .fixed_decimals(decimals)
                .suffix(suffix),
        );
        if edit.clicked() || edit.changed() {
            sel.param = value_id.clone();
        }
        changed |= edit.changed();
    }
    if changed {
        let new = ((v / step).round() * step).clamp(min, max) / factor;
        if (new - old).abs() > 1e-7 {
            fx::edit_number(e, &value_id, frame, new, false);
        } else {
            changed = false;
        }
    }
    if let Some(keys) = e.keyframes.get(&value_id).filter(|k| !k.is_empty()) {
        ui.horizontal(|ui| {
            for (k, prev) in [
                (
                    keys.iter().rev().find(|k| (k.frame as i64) < time.frame),
                    true,
                ),
                (keys.iter().find(|k| (k.frame as i64) > time.frame), false),
            ] {
                if let Some(k) = k {
                    let label = if prev {
                        format!("‹ {}f", k.frame)
                    } else {
                        format!("{}f ›", k.frame)
                    };
                    if ui.button(label).clicked() {
                        time.jump = Some(k.frame);
                    }
                }
            }
        });
    }
    changed
}

fn parameter(
    ui: &mut egui::Ui,
    e: &mut Effect,
    param: &EffectParam,
    sel: &mut Selection,
    time: &mut fx::ParameterTime,
) -> bool {
    let p = theme::palette();
    match param.kind.as_str() {
        "float" | "angle" => numeric(ui, e, param, sel, time),
        "switch" => {
            let mut on = fx::value(
                e,
                &param.id,
                0.,
                if param.default.as_bool() == Some(true) {
                    1.
                } else {
                    0.
                },
            ) > 0.;
            let old = on;
            let (r, res) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.), Sense::click());
            if res.clicked() {
                on = !on;
            }
            let center = r.right_center() - Vec2::X * 32.;
            let track = Rect::from_center_size(center, Vec2::new(36., 16.));
            ui.painter()
                .rect_filled(track, 8., if on { p.accent } else { p.panel });
            ui.painter().circle_filled(
                center + Vec2::X * if on { 9. } else { -9. },
                10.,
                if on { p.ink } else { p.text },
            );
            let label = ui.painter().layout(
                param.label.clone(),
                theme::font_regular(13.),
                p.text,
                (r.width() - 65.).max(12.),
            );
            ui.painter().galley(
                r.left_center() + Vec2::new(6., -label.size().y * 0.5),
                label,
                p.text,
            );
            if on != old {
                e.parameters.insert(param.id.clone(), on.into());
            }
            old != on
        }
        "color" => {
            let hex = e
                .parameters
                .get(&param.id)
                .unwrap_or(&param.default)
                .as_str()
                .unwrap_or("#ffffff")
                .trim_start_matches('#');
            let [alpha, r, g, b] = u32::from_str_radix(hex, 16)
                .unwrap_or_default()
                .to_be_bytes();
            let mut rgba = [r, g, b, if hex.len() == 6 { 255 } else { alpha }];
            let edited = ui
                .horizontal(|ui| {
                    ui.set_height(46.);
                    ui.label(&param.label);
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let changed = ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed();
                        ui.colored_label(p.text_muted, format!("{r} {g} {b}"));
                        changed
                    })
                    .inner
                })
                .inner;
            if edited {
                let [r, g, b, a] = rgba;
                e.parameters.insert(
                    param.id.clone(),
                    format!("#{a:02x}{r:02x}{g:02x}{b:02x}").into(),
                );
            }
            edited
        }
        _ => {
            ui.add_space(6.);
            let changed = fx::parameter(ui, e, time, param);
            ui.add_space(6.);
            changed
        }
    }
}

fn controls(
    ui: &mut egui::Ui,
    e: &mut Effect,
    params: &[EffectParam],
    sel: &mut Selection,
    time: &mut fx::ParameterTime,
) -> bool {
    let p = theme::palette();
    let mut changed = false;
    let mut groups = vec![None];
    for param in params {
        if !groups.contains(&param.section.as_deref()) {
            groups.push(param.section.as_deref());
        }
    }
    for group in groups {
        if let Some(section) = group {
            let id = ui.make_persistent_id(("section", section));
            let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
            let (r, res) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.), Sense::click());
            if res.clicked() {
                open = !open;
                sel.hint_until = 0.;
                if open {
                    ui.scroll_to_rect(r, Some(egui::Align::Min));
                }
                ui.data_mut(|d| d.insert_temp(id, open));
            }
            ui.painter().rect_filled(
                r.shrink2(Vec2::new(0., 1.)),
                0.,
                if open { p.panel } else { p.card },
            );
            arrow(
                ui,
                Rect::from_center_size(r.left_center() + Vec2::X * 23., Vec2::splat(24.)),
                open,
            );
            ui.painter().text(
                r.left_center() + Vec2::X * 44.,
                Align2::LEFT_CENTER,
                section_title(section),
                theme::font_regular(14.),
                p.text,
            );
            if !open {
                continue;
            }
            if section == "ray" {
                note(ui,"Increase precision for better edge quality. Decrease it for faster preview performance. For best results, use a precision between 30 and 60.");
            }
        }
        for param in params.iter().filter(|v| v.section.as_deref() == group) {
            changed |= ui
                .push_id(&param.id, |ui| parameter(ui, e, param, sel, time))
                .inner;
        }
    }
    match fx::key(e) {
        "boxblur" => note(ui, "For a smoother blur, try Gaussian Blur."),
        "pyramid" | "flip" | "bumpmap" | "brightnesscontrast" | "fade" | "scaleassist"
        | "parenthelper" | "particles" | "turbulentdisplace" => {}
        name if fx::is_color(name) => note(ui, "Preview on solid fills."),
        _ => note(
            ui,
            "Settings are saved. Live preview is unavailable for this effect.",
        ),
    }
    changed
}

pub(super) fn draw(ui: &mut egui::Ui, s: &mut EditorState) -> bool {
    let Some(l) = s.selected() else { return false };
    let Some(index) = l
        .effects
        .iter()
        .position(|e| s.expanded_effect.as_ref() == Some(&e.id))
    else {
        return false;
    };
    let e = &l.effects[index];
    let Some(d) = s.effect_catalog.as_ref().and_then(|c| c.get(fx::key(e))) else {
        return false;
    };
    let name = crate::effect_menu::ENTRIES
        .iter()
        .find(|entry| entry.0 == d.key)
        .map_or_else(|| d.name.clone(), |entry| entry.1.to_owned());
    let params = parameters(&d.params, e);
    let effect_id = e.id.clone();
    let start = l.start_sec;
    let count = l.effects.len();
    let fps = s.fps();
    let mut time = fx::ParameterTime {
        frame: ((s.playhead_sec - start) * fps).round() as i64,
        jump: None,
    };
    let frame = time.frame.max(0) as u64;
    let p = theme::palette();
    let area = ui.available_rect_before_wrap();
    let mut left = area;
    left.max.x = left.left() + (area.width() * 0.164).clamp(38., 60.);
    left.max.y = left.bottom().min(left.top() + 216.);
    let row = |i: usize| {
        Rect::from_min_size(
            left.min + Vec2::Y * (i as f32 * left.height() / 4.),
            Vec2::new(left.width(), left.height() / 4.),
        )
    };
    let mut main = area.shrink2(Vec2::new(6., 6.));
    main.min.x = left.right() + 6.;
    ui.painter().rect_filled(area, 0., p.panel_alt);
    ui.painter().rect_filled(left, 0., p.header);
    ui.painter().rect_filled(main, 5., p.surface_hover);
    let mut title = Rect::from_min_size(main.min, Vec2::new(main.width(), 35.));
    title.max.x -= 70.;
    let back = widgets::transport_button(ui, row(0), Icon::ArrowLeft, 21., false, "Effect stack");
    if back.clicked()
        || ui
            .interact(title, ui.make_persistent_id("collapse-fx"), Sense::click())
            .clicked()
    {
        s.expanded_effect = None;
        return true;
    }
    arrow(
        ui,
        Rect::from_center_size(title.left_center() + Vec2::X * 17., Vec2::splat(20.)),
        true,
    );
    let color = if e.enabled { p.text } else { p.text_muted };
    let available = (title.width() - 31.).max(24.);
    let font = if title.width() < 126. || name.len() > 17 {
        11.
    } else {
        14.
    };
    let label = ui
        .painter()
        .layout(name, theme::font_regular(font), color, available);
    ui.painter_at(title).galley(
        title.left_center() + Vec2::new(31., -label.size().y * 0.5),
        label,
        color,
    );
    let end =
        |i: f32| Rect::from_min_size(main.right_top() - Vec2::X * (i * 35.), Vec2::splat(35.));
    let more = widgets::transport_button(ui, end(2.), Icon::More, 20., false, "Effect options");
    let delete =
        widgets::transport_button(ui, end(1.), Icon::Delete, 20., false, "Remove effect").clicked();
    let body = Rect::from_min_max(main.min + Vec2::new(2., 36.), main.max - Vec2::splat(2.));
    let mut sel = std::mem::take(&mut s.effect_ui);
    if sel.effect != effect_id {
        sel.effect = effect_id.clone();
        sel.param = params
            .iter()
            .find(|p| matches!(p.kind.as_str(), "float" | "angle"))
            .map(|p| p.id.clone())
            .unwrap_or_default();
        sel.hint_until = ui.input(|i| i.time) + 2.5;
    }
    let before = s.edit_snapshot(ui);
    let e = &mut s.selected_mut().unwrap().effects[index];
    let mut changed = false;
    let mut reorder = None;
    let mut open_browser = false;
    egui::Popup::menu(&more).show(|ui| {
        if ui
            .button(if e.enabled {
                "Disable effect"
            } else {
                "Enable effect"
            })
            .clicked()
        {
            e.enabled = !e.enabled;
            changed = true;
            ui.close();
        }
        ui.label("Effect mix");
        changed |= effect_strength_slider(ui, &mut e.strength);
        for (label, target) in [
            ("Move Up", index.checked_sub(1)),
            ("Move Down", (index + 1 < count).then_some(index + 1)),
        ] {
            if ui
                .add_enabled(target.is_some(), egui::Button::new(label))
                .clicked()
            {
                reorder = target;
                ui.close();
            }
        }
        if ui.button("+ Add Effect").clicked() {
            open_browser = true;
            ui.close();
        }
    });
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(("effect", &effect_id))
            .max_rect(body),
        |ui| {
            ui.set_clip_rect(body.intersect(ui.clip_rect()));
            ui.spacing_mut().item_spacing = Vec2::new(3., 0.);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.set_width(body.width());
                    changed |= controls(ui, e, &params, &mut sel, &mut time);
                });
        },
    );
    let param = sel.param.as_str();
    let has = e
        .keyframes
        .get(param)
        .is_some_and(|ks| ks.iter().any(|k| k.frame == frame));
    let numeric = !param.is_empty();
    if widgets::transport_button(ui, row(1), Icon::Keyframe, 22., has, "Parameter key").clicked()
        && numeric
    {
        let v = fx::value(e, param, frame as f32, 0.);
        fx::edit_number(e, param, frame, v, true);
        changed = true;
    }
    let curve = widgets::transport_button(ui, row(2), Icon::Curve, 21., false, "Keyframe easing");
    egui::Popup::menu(&curve).show(|ui| {
        let Some(k) = e
            .keyframes
            .get_mut(param)
            .and_then(|keys| keys.iter_mut().rev().find(|k| k.frame <= frame))
        else {
            ui.label("Add a parameter key first.");
            return;
        };
        for (mode, label) in [
            (Interpolation::Linear, "Linear"),
            (Interpolation::Bezier, "Ease In/Out"),
            (Interpolation::Hold, "Hold"),
        ] {
            if ui
                .selectable_label(k.interpolation == mode, label)
                .clicked()
            {
                k.interpolation = mode;
                changed = true;
                ui.close();
            }
        }
    });
    let actions =
        widgets::transport_button(ui, row(3), Icon::More, 20., false, "Parameter options");
    egui::Popup::menu(&actions).show(|ui| {
        if ui
            .add_enabled(numeric, egui::Button::new("Reset parameter"))
            .clicked()
        {
            let default = params
                .iter()
                .find(|p| p.id == param)
                .map(|p| p.default.clone())
                .unwrap_or_else(|| 0.into());
            e.keyframes.remove(param);
            e.parameters.insert(param.into(), default);
            changed = true;
            ui.close();
        }
        if ui.button("Clear parameter keys").clicked() {
            let value = fx::value(e, param, frame as f32, 0.);
            if e.keyframes.remove(param).is_some() {
                e.parameters.insert(param.into(), value.into());
                changed = true;
            }
            ui.close();
        }
    });
    s.effect_ui = sel;
    if let Some(to) = reorder {
        let stack = &mut s.selected_mut().unwrap().effects;
        let fx = stack.remove(index);
        stack.insert(to, fx);
        changed = true;
    }
    if delete {
        s.selected_mut().unwrap().effects.remove(index);
        s.expanded_effect = None;
        changed = true;
    }
    if changed {
        s.record_edit(ui, before);
    }
    if let Some(t) = time.jump {
        s.playing = false;
        s.seek(start + t as f32 / fps);
    }
    if open_browser {
        s.tab = InspectorTab::Browser;
        s.effect_search.clear();
        s.effect_browser_category = None;
        s.effect_favorites_only = false;
        s.effect_detail = None;
    }
    true
}

pub(crate) fn stage(
    ui: &egui::Ui,
    s: &mut EditorState,
    stage: Rect,
    response: &egui::Response,
) -> bool {
    if s.tab != InspectorTab::Effects
        || !s.inspector_open
        || s.expanded_effect.as_ref() != Some(&s.effect_ui.effect)
    {
        return false;
    }
    let axes = if ORIENTATION.contains(&s.effect_ui.param.as_str()) {
        ORIENTATION
    } else if ROTATION.contains(&s.effect_ui.param.as_str()) {
        ROTATION
    } else {
        return false;
    };
    let Some(layer) = s.selected() else {
        return false;
    };
    let Some(index) = layer
        .effects
        .iter()
        .position(|e| e.id == s.effect_ui.effect && fx::key(e) == "pyramid")
    else {
        return false;
    };
    let frame = fx::frame(s, layer).round() as u64;
    if response.drag_started() {
        s.record_history();
        s.effect_ui.hint_until = 0.;
    }
    if response.dragged() {
        let e = &mut s.selected_mut().unwrap().effects[index];
        let delta = response.drag_delta();
        for (id, d) in [(axes[0], -delta.y), (axes[1], delta.x)] {
            if d != 0. {
                let v = fx::value(e, id, frame as f32, 0.);
                fx::edit_number(e, id, frame, (v + d * 0.6).clamp(-3600., 3600.), false);
            }
        }
        s.dirty = true;
    }
    let remaining = s.effect_ui.hint_until - ui.input(|i| i.time);
    if remaining > 0. {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(remaining));
        let p = ui.painter();
        let r = Rect::from_center_size(stage.center(), Vec2::new(176., 110.).min(stage.size()));
        p.rect_filled(r, 7., Color32::from_rgba_unmultiplied(22, 28, 35, 196));
        for dir in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            p.arrow(
                r.center() + dir * (if dir.x == 0. { 23. } else { 49. }),
                dir * 23.,
                Stroke::new(1., Color32::WHITE),
            );
        }
        p.text(
            r.center() - Vec2::Y * 10.,
            Align2::CENTER_CENTER,
            "Swipe to Adjust",
            theme::font_regular(11.),
            Color32::WHITE,
        );
        p.text(
            r.center() + Vec2::Y * 8.,
            Align2::CENTER_CENTER,
            if axes == ORIENTATION {
                "Orientation"
            } else {
                "Rotation"
            },
            theme::font_bold(15.),
            theme::palette().mint,
        );
    }
    true
}
