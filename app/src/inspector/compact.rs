//! Bounded phone panels. Only the contents of long lists scroll, so the
//! action rail, ruler and selected layer remain available while editing.
use super::*;
use crate::state::{ColorKeyframe, OpacityKeyframe};

pub(super) fn contrast(c: Color32) -> Color32 {
    if c.intensity() > 0.5 {
        Color32::from_rgb(17, 21, 31)
    } else {
        Color32::WHITE
    }
}
fn block(ui: &mut egui::Ui, rect: Rect, show: impl FnOnce(&mut egui::Ui)) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(rect));
        ui.spacing_mut().item_spacing = Vec2::splat(4.);
        show(ui)
    });
}
fn cell(rect: Rect, n: usize, i: usize) -> Rect {
    let w = rect.width() / n as f32;
    Rect::from_min_size(
        rect.min + Vec2::X * (i as f32 * w),
        Vec2::new(w, rect.height()),
    )
}
fn row(rect: Rect, n: usize, i: usize) -> Rect {
    let h = rect.height() / n as f32;
    Rect::from_min_size(
        rect.min + Vec2::Y * (i as f32 * h),
        Vec2::new(rect.width(), h),
    )
}
fn button(ui: &mut egui::Ui, r: Rect, icon: Icon, name: &str, on: bool) -> bool {
    let p = theme::palette();
    let response = ui.interact(r, ui.make_persistent_id(name), Sense::click());
    if on || response.hovered() {
        ui.painter().rect_filled(
            r.shrink(2.),
            5.,
            if on { p.input_bg } else { p.surface_hover },
        );
    }
    widgets::paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(r.center(), Vec2::splat(20.)),
        if on { p.accent } else { p.text },
    );
    response.on_hover_text(name).clicked()
}
fn rail(ui: &mut egui::Ui, area: Rect) -> (Rect, Rect) {
    let mut left = area;
    left.max.x += (area.width() * 0.165).clamp(39., 60.) - area.width();
    ui.painter().rect_filled(left, 0., theme::palette().panel);
    let mut main = area.shrink2(Vec2::new(6., 9.));
    main.min.x = left.right() + 6.;
    (left, main)
}
pub(super) fn draw(ui: &mut egui::Ui, s: &mut EditorState) -> bool {
    use InspectorTab::*;
    let area = ui.available_rect_before_wrap();
    if s.tab == Add {
        add(ui, s, area);
        return true;
    }
    if s.selected().is_none() {
        return false;
    }
    // Reserve vertical swipes for the position pad while it fits the panel.
    if s.tab == Transform
        && !s.transform_curve_open
        && !s.editing_keys()
        && s.transform_subtab == TransformSubTab::Position
        && area.height() >= 200.
    {
        block(ui, area.shrink2(Vec2::new(6., 4.)), |ui| transform(ui, s));
        return true;
    }
    if !matches!(
        s.tab,
        ColorFill | Blending | EditShape | LayerActions | Camera | Drawing | BorderShadow | Effects
    ) {
        return false;
    }
    let p = theme::palette();
    ui.painter().rect_filled(area, 0., p.panel_alt);
    match s.tab {
        LayerActions => actions(ui, s, area),
        ColorFill | Blending => properties(ui, s, area),
        EditShape => shape(ui, s, area),
        Camera => camera_panel(ui, s, area),
        BorderShadow => border(ui, s, area),
        Drawing => drawing_panel(ui, s, area),
        Effects => block(ui, area.shrink(6.), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("effect-stack")
                .show(ui, |ui| effects(ui, s));
        }),
        _ => unreachable!(),
    }
    true
}
fn properties(ui: &mut egui::Ui, s: &mut EditorState, area: Rect) {
    let color = s.tab == InspectorTab::ColorFill;
    let (left, main) = rail(ui, area);
    let time = s.playhead_sec;
    let fps = s.fps();
    let frame = (time * fps).round();
    let here = |t: f32| (t * fps).round() == frame;
    let l = s.selected().unwrap();
    let (has, n) = if color {
        (
            l.color_keyframes.iter().any(|k| here(k.time_sec)),
            l.color_keyframes.len(),
        )
    } else {
        (
            l.opacity_keyframes.iter().any(|k| here(k.time_sec)),
            l.opacity_keyframes.len(),
        )
    };
    let curve_open = if color {
        s.color_curve_open
    } else {
        s.blending_curve_open
    };
    if curve_open {
        block(ui, area.shrink(5.), |ui| crate::animation::graph(ui, s));
        return;
    }
    if button(ui, row(left, 4, 0), Icon::ArrowLeft, "Back to layer", false) {
        s.tab = InspectorTab::LayerActions;
        return;
    }
    let toggle = button(ui, row(left, 4, 1), Icon::Keyframe, "Toggle keyframe", has);
    let alert = ui.make_persistent_id("two-keys");
    if button(ui, row(left, 4, 2), Icon::Curve, "Edit easing", false) {
        if n < 2 {
            ui.data_mut(|d| d.insert_temp(alert, true));
        } else if color {
            s.color_curve_open = true;
        } else {
            s.blending_curve_open = true;
        }
    }
    if ui.data(|d| d.get_temp::<bool>(alert)).unwrap_or(false) {
        let dialog = egui::Modal::new(alert).show(ui.ctx(), |ui| {
            ui.set_width((area.width() - 64.).clamp(120., 270.));
            ui.heading("Keyframes Required");
            ui.label("Add at least two keyframes on this property to edit the easing curve.");
            ui.button("OK").clicked()
        });
        if dialog.inner || dialog.should_close() {
            ui.data_mut(|d| d.remove::<bool>(alert));
        }
    }
    let before = s.edit_snapshot(ui);
    let mut changed = false;
    let mut sample = false;
    let mut open_picker = false;
    let mut pattern = None;
    if color && s.selected().unwrap().fill_mode == FillMode::Media {
        ensure_pattern_previews(ui.ctx(), s);
    }
    let previews = BUILTIN_PATTERNS.map(|id| s.image_previews.get(id).map(|t| t.0.id()));
    let mut group = s.blending_open_group.clone();
    let layer = s.selected_mut().unwrap();
    if color {
        let mut tabs = main;
        tabs.max.y = tabs.top() + 32.;
        let p = theme::palette();
        ui.painter().rect_filled(tabs, 5., p.surface);
        for (i, (mode, icon, label)) in [
            (FillMode::None, Icon::Circle, "No fill"),
            (FillMode::Solid, Icon::ColorFill, "Solid"),
            (FillMode::Gradient, Icon::Mask, "Gradient"),
            (FillMode::Media, Icon::Layers, "Media fill"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = cell(tabs, 4, i);
            if button(ui, r, icon, label, layer.fill_mode == mode) && layer.fill_mode != mode {
                layer.fill_mode = mode;
                changed = true;
            }
            if i == 0 {
                ui.painter().line_segment(
                    [
                        r.center() + Vec2::new(-7., 7.),
                        r.center() + Vec2::new(7., -7.),
                    ],
                    Stroke::new(1.3, p.text),
                );
            }
            if i == 2 {
                let a = Rect::from_center_size(r.center(), Vec2::splat(18.));
                for j in 0..18 {
                    ui.painter().rect_filled(
                        cell(a, 18, j),
                        0.,
                        Color32::from_gray(45 + j as u8 * 12),
                    );
                }
                ui.painter()
                    .rect_stroke(a, 2., Stroke::new(1., p.text), egui::StrokeKind::Outside);
            }
        }
        let body = Rect::from_min_max(tabs.left_bottom() + Vec2::Y * 8., main.max);
        let old = layer.color;
        match layer.fill_mode {
            FillMode::Solid => {
                sample = palette_grid(ui, body, &mut layer.color);
            }
            FillMode::None => block(ui, body, |ui| {
                ui.centered_and_justified(|ui| {
                    if ui.button("Restore Solid Color").clicked() {
                        layer.fill_mode = FillMode::Solid;
                        changed = true;
                    }
                });
            }),
            mode => block(ui, body, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("fill-content")
                    .show(ui, |ui| {
                        if mode == FillMode::Gradient {
                            changed |= gradient_controls(ui, layer, ui.available_width(), p);
                        } else {
                            let (edited, which, open) =
                                media_controls(ui, layer, &previews, ui.available_width(), p);
                            changed |= edited;
                            pattern = which;
                            open_picker = open;
                        }
                    });
            }),
        }
        if toggle {
            if has {
                layer.color_keyframes.retain(|k| !here(k.time_sec));
            } else {
                layer.color_keyframes.push(ColorKeyframe {
                    time_sec: frame / fps,
                    color: layer.color,
                    curve: None,
                });
                layer
                    .color_keyframes
                    .sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
            }
            changed = true;
        }
        if old != layer.color {
            if layer.kind == LayerKind::Drawing {
                for stroke in &mut layer.strokes {
                    stroke.color = layer.color;
                }
            }
            if let Some(k) = layer.color_keyframes.iter_mut().find(|k| here(k.time_sec)) {
                k.color = layer.color;
            }
            changed = true;
        }
    } else {
        let mut top = main;
        top.max.y = top.top() + if main.height() < 150. { 24. } else { 30. };
        block(ui, top, |ui| {
            ui.add_space(3.);
            draw_blending_opacity_row(ui, layer, &mut changed);
        });
        if changed {
            if let Some(k) = layer
                .opacity_keyframes
                .iter_mut()
                .find(|k| here(k.time_sec))
            {
                k.opacity = layer.opacity;
            }
        }
        if toggle {
            if has {
                layer.opacity_keyframes.retain(|k| !here(k.time_sec));
            } else {
                layer.opacity_keyframes.push(OpacityKeyframe {
                    time_sec: frame / fps,
                    opacity: layer.opacity,
                    curve: None,
                });
                layer
                    .opacity_keyframes
                    .sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
            }
            changed = true;
        }
        let list = Rect::from_min_max(top.left_bottom() + Vec2::Y * 4., main.max);
        block(ui, list, |ui| {
            blend_list(ui, layer, &mut group, &mut changed)
        });
    }
    let layer_id = layer.id.clone();
    s.blending_open_group = group;
    if changed {
        s.record_edit(ui, before);
    }
    if sample {
        s.sample_color = true;
    }
    if let Some(name) = pattern {
        if let Some(preview) = s.image_previews.get(name).cloned() {
            s.image_previews
                .insert(fill_preview_key(&layer_id), preview);
        }
    }
    if open_picker {
        import_fill_media(ui, s);
    }
}

pub(crate) fn palette_grid(ui: &mut egui::Ui, area: Rect, color: &mut [u8; 4]) -> bool {
    let p = theme::palette();
    let w = (area.width() * 0.18).clamp(33., 58.);
    let tools = Rect::from_min_max(Pos2::new(area.right() - w, area.top()), area.max);
    let mut body = area;
    body.max.x = tools.left() - 4.;
    let id = ui.make_persistent_id("wheel");
    let mut wheel = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let mut sample = false;
    for (i, name) in ["Eyedropper", "Color wheel", "Swatches"]
        .into_iter()
        .enumerate()
    {
        let r = row(tools, 3, i);
        let response = ui.interact(r, ui.make_persistent_id(name), Sense::click());
        let active = (i == 1 && wheel) || (i == 2 && !wheel);
        ui.painter().rect_filled(
            r.shrink(1.),
            3.,
            if active { p.input_bg } else { p.surface },
        );
        paint_color_fill_tool(
            ui.painter(),
            Rect::from_center_size(r.center(), Vec2::splat(21.)),
            i,
            if active { p.accent } else { p.text },
        );
        if response.on_hover_text(name).clicked() {
            if i == 0 {
                sample = true;
            } else {
                wheel = i == 1;
                ui.data_mut(|d| d.insert_temp(id, wheel));
            }
        }
    }
    ui.painter().rect_filled(body, 5., p.input_bg);
    let [r, g, b, a] = *color;
    let rgb = Color32::from_rgb(r, g, b);
    let code = format!("#{r:02X}{g:02X}{b:02X} ({}%)", (a as u16 * 100 + 127) / 255);
    if !wheel {
        let mut header = body;
        header.max.y += (body.height() * 0.21).clamp(24., 31.) - body.height();
        ui.painter().rect_filled(header, 4., rgb);
        ui.painter().text(
            header.center(),
            Align2::CENTER_CENTER,
            code,
            theme::font_medium(12.),
            contrast(rgb),
        );
        let resp = ui.interact(header, ui.make_persistent_id("open-color"), Sense::click());
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_max_width(200.);
            for (i, label) in ["R", "G", "B", "Alpha"].into_iter().enumerate() {
                ui.add(egui::Slider::new(&mut color[i], 0..=255).text(label));
            }
        });
        let size = ((body.width() - 32.) / 7.)
            .min((body.bottom() - header.bottom() - 12.) * 0.5)
            .max(5.);
        let origin = Pos2::new(
            body.center().x - (7. * size + 24.) * 0.5,
            header.bottom() + 5.,
        );
        let mut current = color_from_bytes(*color);
        widgets::swatches(ui, origin, size, &mut current);
        if current != color_from_bytes(*color) {
            *color = current.to_srgba_unmultiplied();
        }
    } else {
        color_wheel(ui, body, color);
    }
    sample
}

fn color_wheel(ui: &mut egui::Ui, body: Rect, color: &mut [u8; 4]) {
    let mut hsv = egui::ecolor::Hsva::from_srgba_unmultiplied(*color);
    let rect = body.shrink(4.);
    let half = (rect.width() - 18.) * 0.5;
    let ring = Rect::from_center_size(
        Pos2::new(rect.left() + half * 1.5, rect.center().y),
        Vec2::splat(half.min(rect.height()) - 3.),
    );
    let sv = Rect::from_min_size(rect.min, Vec2::new(half - 5., rect.height()));
    let alpha = Rect::from_min_max(Pos2::new(rect.right() - 13., rect.top()), rect.max);
    let mut changed = false;
    for (i, r) in [sv, ring, alpha].into_iter().enumerate() {
        let response = ui.interact(
            r,
            ui.make_persistent_id(("hsv", i)),
            Sense::click_and_drag(),
        );
        if let Some(pt) = response
            .interact_pointer_pos()
            .filter(|_| response.clicked() || response.dragged())
        {
            let y = 1. - ((pt.y - r.top()) / r.height()).clamp(0., 1.);
            match i {
                0 => {
                    hsv.s = ((pt.x - r.left()) / r.width()).clamp(0., 1.);
                    hsv.v = y;
                }
                1 => {
                    hsv.h = (pt - r.center()).angle().rem_euclid(std::f32::consts::TAU)
                        / std::f32::consts::TAU
                }
                _ => hsv.a = y,
            }
            changed = true;
        }
    }
    let brush = |h, s, v| Color32::from(egui::ecolor::Hsva::new(h, s, v, 1.));
    let paint = ui.painter();
    for i in 0..48 {
        let t = i as f32 / 47.;
        let line = row(sv, 48, i);
        let mut m = egui::Mesh::default();
        let a = brush(hsv.h, 0., 1. - t);
        let b = brush(hsv.h, 1., 1. - t);
        for (pos, c) in [
            (line.left_top(), a),
            (line.right_top(), b),
            (line.right_bottom(), b),
            (line.left_bottom(), a),
        ] {
            m.colored_vertex(pos, c);
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        paint.add(egui::Shape::mesh(m));
        paint.rect_filled(
            row(alpha, 48, i).expand(0.5),
            0.,
            brush(hsv.h, hsv.s, hsv.v * (1. - t)),
        );
    }
    let radius = ring.width() * 0.44;
    let point = |f: f32| ring.center() + Vec2::angled(f * std::f32::consts::TAU) * radius;
    for i in 0..96 {
        let f = i as f32 / 96.;
        paint.line_segment(
            [point(f), point(f + 0.014)],
            Stroke::new(radius * 0.22, brush(f, 1., 1.)),
        );
    }
    let fill = brush(hsv.h, hsv.s, hsv.v);
    paint.circle_filled(ring.center(), radius * 0.73, fill);
    if radius > 30. {
        let [r, g, b, a] = hsv.to_srgba_unmultiplied();
        paint.text(
            ring.center(),
            Align2::CENTER_CENTER,
            format!(
                "#{r:02X}{g:02X}{b:02X}\n({}%)",
                (a as u16 * 100 + 127) / 255
            ),
            theme::font_medium((radius * 0.2).clamp(7., 10.)),
            contrast(fill),
        );
    }
    for pos in [
        point(hsv.h),
        Pos2::new(
            sv.left() + sv.width() * hsv.s,
            sv.bottom() - sv.height() * hsv.v,
        ),
        Pos2::new(alpha.center().x, alpha.bottom() - alpha.height() * hsv.a),
    ] {
        paint.circle_stroke(pos, 4., Stroke::new(3., Color32::BLACK));
        paint.circle_stroke(pos, 4., Stroke::new(1.5, Color32::WHITE));
    }
    if changed {
        *color = hsv.to_srgba_unmultiplied();
    }
}
fn blend_list(ui: &mut egui::Ui, layer: &mut Layer, open: &mut Option<String>, changed: &mut bool) {
    let p = theme::palette();
    let list_height = ui.available_height();
    let active = open.get_or_insert_with(|| {
        if layer.blend_mode == BlendMode::Normal {
            String::new()
        } else {
            layer.blend_mode.group().to_owned()
        }
    });
    let expanded = BLEND_CATEGORIES
        .iter()
        .find(|c| !c.single && c.name == active);
    egui::ScrollArea::vertical()
        .id_salt(("blend", active.clone()))
        .show(ui, |ui| {
            for category in BLEND_CATEGORIES {
                if expanded.is_some_and(|c| c.name != category.name) {
                    continue;
                }
                let is_active = category.modes.contains(&layer.blend_mode);
                let (r, click) = ui.allocate_exact_size(
                    Vec2::new(
                        ui.available_width(),
                        if list_height < 120. { 26. } else { 34. },
                    ),
                    Sense::click(),
                );
                ui.painter().rect_filled(r, 4., p.card);
                let caret = if category.single {
                    ""
                } else if expanded.is_some() {
                    "−   "
                } else {
                    "›   "
                };
                ui.painter().text(
                    r.left_center() + Vec2::X * 9.,
                    Align2::LEFT_CENTER,
                    format!("{caret}{}", category.name),
                    theme::font_medium(12.),
                    p.text,
                );
                if is_active {
                    let name = layer.blend_mode.label();
                    let c = r.right_center() - Vec2::X * 14.;
                    if r.width() > 220. || name.len() < 10 {
                        ui.painter().text(
                            c - Vec2::X * 14.,
                            Align2::RIGHT_CENTER,
                            name,
                            theme::font_medium(11.),
                            p.accent,
                        );
                    }
                    ui.painter().circle_filled(c, 8., p.mint);
                    ui.painter().add(egui::Shape::line(
                        vec![
                            c + Vec2::new(-4., 0.),
                            c + Vec2::new(-1., 3.),
                            c + Vec2::new(4., -3.),
                        ],
                        Stroke::new(1.6, p.ink),
                    ));
                }
                if click.clicked() {
                    if category.single {
                        *changed |= layer.blend_mode != BlendMode::Normal;
                        layer.blend_mode = BlendMode::Normal;
                    } else if expanded.is_some() {
                        active.clear();
                    } else {
                        *active = category.name.into();
                    }
                }
                if expanded.is_some() {
                    let cols = if r.width() >= 270. { 5 } else { 3 };
                    let rows = category.modes.len().div_ceil(cols) as f32;
                    let h = ((list_height - r.height() - 2.) / rows - ui.spacing().item_spacing.y)
                        .clamp(30., 60.);
                    for chunk in category.modes.chunks(cols) {
                        let (strip, _) =
                            ui.allocate_exact_size(Vec2::new(r.width(), h), Sense::hover());
                        for (i, &mode) in chunk.iter().enumerate() {
                            let target = cell(strip, cols, i);
                            let thumb = Rect::from_center_size(
                                target.center_top() + Vec2::Y * (h - 14.) * 0.5,
                                Vec2::new((target.width() - 6.).min(51.), h - 14.),
                            );
                            let resp = ui.interact(
                                target,
                                ui.make_persistent_id(mode.label()),
                                Sense::click(),
                            );
                            let on = layer.blend_mode == mode;
                            paint_blend_preview(
                                ui.painter(),
                                thumb,
                                mode,
                                on,
                                resp.hovered(),
                                layer.color32(),
                            );
                            let size =
                                (target.width() * 1.7 / mode.label().len() as f32).clamp(8., 10.5);
                            ui.painter_at(target).text(
                                target.center_bottom() - Vec2::Y * 1.,
                                Align2::CENTER_BOTTOM,
                                mode.label(),
                                theme::font_medium(size),
                                if on { p.accent } else { p.text },
                            );
                            if resp.clicked() && !on {
                                layer.blend_mode = mode;
                                *changed = true;
                            }
                        }
                    }
                }
            }
        });
}

fn actions(ui: &mut egui::Ui, s: &mut EditorState, area: Rect) {
    use InspectorTab::*;
    let p = theme::palette();
    let l = s.selected().unwrap();
    let kind = l.kind;
    let audio = crate::audio::is_audio(l);
    let group = l.is_group;
    let vector = l.vector.is_some();
    let a = area.shrink2(Vec2::new(13., 10.));
    let mut top = a;
    top.max.y = a.top() + (a.height() * 0.24).min(43.);
    let actions = TimingButton::row(s);
    let muted = l.muted_audio;
    for (i, action) in actions.iter().enumerate() {
        let (icon, label) = action.appearance(muted);
        let r = cell(top, actions.len(), i).shrink(1.5);
        ui.painter().rect_filled(r, 4., p.card);
        if button(ui, r, icon, label, false) {
            action.apply(s);
        }
    }
    let mut tools = Rect::from_min_max(top.left_bottom() + Vec2::Y * 5., a.max);
    let mut line = |rect: Rect, items: &[(Icon, &str, InspectorTab)]| {
        for (i, &(icon, label, tab)) in items.iter().enumerate() {
            let r = cell(rect, items.len(), i).shrink(2.);
            let click = ui.interact(r, ui.make_persistent_id(label), Sense::click());
            ui.painter().rect_filled(
                r,
                4.,
                if click.hovered() {
                    p.surface_hover
                } else {
                    p.card
                },
            );
            let icon_size = (r.height() * 0.43).clamp(14., 23.);
            widgets::paint_icon(
                ui.painter(),
                icon,
                Rect::from_center_size(r.center() - Vec2::Y * 8., Vec2::splat(icon_size)),
                p.text,
            );
            let font = ((r.width() - 4.) * 1.8 / label.len() as f32).clamp(8., 11.);
            let label = if label.len() as f32 * font * 0.54 > r.width() - 2. {
                label
                    .replace(" & ", " &\n")
                    .replace("Edit Shape", "Edit\nShape")
            } else {
                label.to_string()
            };
            ui.painter_at(r).text(
                r.center() + Vec2::Y * 11.,
                Align2::CENTER_CENTER,
                label,
                theme::font_medium(font),
                p.text,
            );
            if click.clicked() {
                if tab == EditShape && group {
                    s.enter_selected_group();
                } else {
                    s.tab = tab;
                }
            }
        }
    };
    if audio {
        line(tools, &[(Icon::Star, "Presets", Presets)]);
        return;
    }
    if !matches!(kind, LayerKind::Camera | LayerKind::Null) {
        line(
            row(tools, 2, 0),
            &[
                (Icon::ColorFill, "Color & Fill", ColorFill),
                (Icon::BorderShadow, "Border & Shadow", BorderShadow),
                (Icon::Blend, "Blending & Opacity", Blending),
            ],
        );
        tools = row(tools, 2, 1);
    }
    let mut items = vec![(Icon::Transform, "Move & Transform", Transform)];
    match kind {
        LayerKind::Null => {}
        LayerKind::Camera => items.push((Icon::Camera, "Camera Options", Camera)),
        LayerKind::Drawing => items.push((Icon::Drawing, "Edit Drawing", Drawing)),
        LayerKind::Text => items.push((Icon::Text, "Edit Text", EditShape)),
        _ => items.push((
            Icon::EditShape,
            if group {
                "Edit Group"
            } else if vector {
                "Edit Points"
            } else {
                "Edit Shape"
            },
            EditShape,
        )),
    }
    items.extend([
        (Icon::Star, "Presets", Presets),
        (Icon::Effects, "Effects", Effects),
    ]);
    line(tools, &items);
}

fn shape(ui: &mut egui::Ui, s: &mut EditorState, area: Rect) {
    let (left, main) = rail(ui, area);
    let fps = s.fps();
    let t = s.playhead_sec;
    let key = |k: &TransformKeyframe| {
        k.channel == crate::animation::Channel::All && (k.time_sec - t).abs() < 0.5 / fps
    };
    let has = s.selected().unwrap().transform_keyframes.iter().any(key);
    if button(ui, row(left, 4, 0), Icon::ArrowLeft, "Layer actions", false) {
        s.tab = InspectorTab::LayerActions;
        return;
    }
    let toggle = button(ui, row(left, 4, 1), Icon::Keyframe, "Shape key", has);
    if button(
        ui,
        row(left, 4, 2),
        Icon::Curve,
        "Shape curve",
        s.shape_curve_open,
    ) {
        s.shape_curve_open = !s.shape_curve_open;
    }
    let curve = s.shape_curve_open;
    let before = s.edit_snapshot(ui);
    let dims = [s.project.width as f32, s.project.height as f32];
    let l = s.selected_mut().unwrap();
    let mut changed = false;
    if toggle {
        toggle_transform_keyframe(l, t, Default::default(), fps);
        changed = true;
    }
    block(ui, main, |ui| {
        if curve {
            changed |= draw_easing_panel(ui, "Shape Curve", &mut l.transform_easing);
            return;
        }
        if l.kind == LayerKind::Text {
            ui.label("Text");
            changed |= ui
                .add(
                    egui::TextEdit::multiline(&mut l.text)
                        .desired_width(main.width())
                        .desired_rows(2),
                )
                .changed();
            changed |= widgets::tick_slider(ui, "Text size", &mut l.scale[1], 0.02..=1., 2);
            return;
        }
        let p = theme::palette();
        let top = row(main, 4, 0);
        let mut choice = top;
        choice.max.x -= 54.;
        let list: Vec<_> = crate::shapes::PAGES
            .iter()
            .flat_map(|page| page.iter().copied())
            .chain(["Polygon", "Bar"])
            .collect();
        let current = list.iter().position(|&n| n == l.shape).unwrap_or(0);
        ui.painter().rect_filled(choice, 4., p.card);
        ui.painter().text(
            choice.center(),
            Align2::CENTER_CENTER,
            &l.shape,
            theme::font_medium(
                ((choice.width() - 35.) * 1.7 / l.shape.len().max(1) as f32).clamp(8., 12.),
            ),
            p.text,
        );
        for (i, (label, delta)) in [("‹", list.len() - 1), ("›", 1)].into_iter().enumerate() {
            let r = cell(choice, 4, 3 * i);
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                theme::font_medium(20.),
                p.text,
            );
            if ui
                .interact(r, ui.make_persistent_id(label), Sense::click())
                .clicked()
            {
                l.shape = list[(current + delta) % list.len()].into();
                changed = true;
            }
        }
        if button(
            ui,
            Rect::from_min_max(choice.right_top() + Vec2::X * 4., top.max),
            Icon::AspectLock,
            "Lock aspect",
            l.aspect_lock,
        ) {
            l.aspect_lock = !l.aspect_lock;
            changed = true;
        }
        let ratio = l.scale[1] / l.scale[0].max(0.001);
        for (i, label) in ["Width", "Height"].into_iter().enumerate() {
            let mut value = l.scale[i] * dims[i];
            if ruler(
                ui,
                row(main, 4, i + 1),
                label,
                &mut value,
                1.,
                2. * dims[i],
                0,
            ) {
                l.scale[i] = value / dims[i];
                if l.aspect_lock {
                    l.scale[1 - i] = if i == 0 {
                        l.scale[0] * ratio
                    } else {
                        l.scale[1] / ratio.max(0.001)
                    };
                }
                changed = true;
            }
        }
        ui.painter().text(
            row(main, 4, 3).center(),
            Align2::CENTER_CENTER,
            format!(
                "{:.0} × {:.0} px",
                l.scale[0] * dims[0],
                l.scale[1] * dims[1]
            ),
            theme::font_medium(11.),
            p.text_muted,
        );
    });
    if changed {
        if let Some(k) = l.transform_keyframes.iter_mut().find(|k| key(k)) {
            k.shape.clone_from(&l.shape);
        }
        l.update_pose_keys(t, 0.5 / fps);
        s.record_edit(ui, before);
    }
}

pub(super) fn ruler(
    ui: &mut egui::Ui,
    r: Rect,
    label: &str,
    v: &mut f32,
    min: f32,
    max: f32,
    dec: usize,
) -> bool {
    let p = theme::palette();
    let r = r.shrink2(Vec2::new(0., 3.));
    let mut name = r;
    name.max.x = name.left() + (r.width() * 0.31).min(90.);
    let mut val = r;
    val.min.x = val.right() - (r.width() * 0.23).min(65.);
    let track = Rect::from_min_max(
        name.right_top() + Vec2::X * 4.,
        val.left_bottom() - Vec2::X * 4.,
    );
    let resp = ui.interact(
        track,
        ui.make_persistent_id(("ruler", label)),
        Sense::click_and_drag(),
    );
    let old = *v;
    if resp.dragged() {
        *v = (*v - resp.drag_delta().x * (max - min) * 0.0025).clamp(min, max);
    }
    let paint = ui.painter();
    paint.rect_filled(name, 4., p.card);
    let text = if label == "Depth of Field" {
        "Depth of\nField".to_owned()
    } else if name.width() < 80. {
        label.replace(' ', "\n")
    } else {
        label.to_owned()
    };
    paint.text(
        name.center(),
        Align2::CENTER_CENTER,
        text,
        theme::font_medium(if name.width() < 60. { 9. } else { 11. }),
        if resp.dragged() { p.accent } else { p.text },
    );
    let n = (track.width() / 8.) as i32;
    for i in -n..=n {
        let x = track.center().x
            + i as f32 * 4.
            + ((*v - min) * 400. / (max - min).max(f32::EPSILON)).rem_euclid(4.);
        let dy = track.height() * if i % 5 == 0 { 0.42 } else { 0.32 };
        paint.vline(
            x,
            track.center().y - dy..=track.center().y + dy,
            Stroke::new(1., p.text_dim.gamma_multiply(0.5)),
        );
    }
    paint.vline(track.center().x, track.y_range(), Stroke::new(1., p.accent));
    ui.put(
        val,
        egui::DragValue::new(v)
            .speed((max - min) * 0.001)
            .range(min..=max)
            .fixed_decimals(dec),
    );
    *v != old
}

fn border(ui: &mut egui::Ui, s: &mut EditorState, area: Rect) {
    let (left, mut main) = rail(ui, area);
    let mut right = area;
    right.min.x = area.right() - left.width();
    main.max.x = right.left() - 5.;
    if button(ui, row(left, 4, 0), Icon::ArrowLeft, "Layer actions", false) {
        s.tab = InspectorTab::LayerActions;
        return;
    }
    let mut tab = s.border_shadow_tab;
    for (i, t) in [
        BorderShadowTab::Stroke,
        BorderShadowTab::Border,
        BorderShadowTab::Shadow,
    ]
    .into_iter()
    .enumerate()
    {
        if paint_bs_subtab(ui, row(right, 3, i).shrink(5.), t, tab == t).clicked() {
            tab = t;
        }
    }
    s.border_shadow_tab = tab;
    let before = s.edit_snapshot(ui);
    let mut trim = s.stroke_trim_target;
    let mut curve = s.border_shadow_curve_open;
    let t = s.playhead_sec;
    let fps = s.fps();
    let l = s.selected_mut().unwrap();
    let mut changed = false;
    let index = l
        .border_shadow_keyframes
        .iter()
        .position(|k| k.tab == tab && (k.time_sec - t).abs() < 0.5 / fps);
    if button(
        ui,
        row(left, 4, 1),
        Icon::Keyframe,
        "Border key",
        index.is_some(),
    ) {
        if let Some(i) = index {
            l.border_shadow_keyframes.remove(i);
        } else {
            l.border_shadow_keyframes.push(BorderShadowKeyframe {
                tab,
                time_sec: (t * fps).round() / fps,
            });
        }
        changed = true;
    }
    if button(ui, row(left, 4, 2), Icon::Curve, "Border curve", curve) {
        curve = !curve;
    }
    block(ui, main, |ui| {
        egui::ScrollArea::vertical()
            .id_salt(("style", tab as u8, curve))
            .show(ui, |ui| {
                if curve {
                    changed |= draw_easing_panel(ui, "Easing", &mut l.border_shadow_easing);
                } else {
                    match tab {
                        BorderShadowTab::Stroke => draw_stroke_pane(ui, l, &mut trim, &mut changed),
                        BorderShadowTab::Border => draw_border_pane(ui, l, &mut changed),
                        BorderShadowTab::Shadow => draw_shadow_pane(ui, l, &mut changed),
                    }
                }
            });
    });
    s.border_shadow_curve_open = curve;
    s.stroke_trim_target = trim;
    if changed {
        s.record_edit(ui, before);
    }
}
fn drawing_panel(ui: &mut egui::Ui, s: &mut EditorState, area: Rect) {
    let mut side = area;
    side.min.x = area.right() - (area.width() * 0.16).clamp(39., 58.);
    for (i, (tool, icon, name)) in [
        (DrawTool::Pencil, Icon::Pencil, "Pencil"),
        (DrawTool::Brush, Icon::Brush, "Brush"),
        (DrawTool::Smudge, Icon::Smudge, "Smudge"),
        (DrawTool::Eraser, Icon::Eraser, "Eraser"),
    ]
    .into_iter()
    .enumerate()
    {
        if button(ui, row(side, 4, i), icon, name, tool == s.draw_tool) {
            s.draw_tool = tool;
        }
    }
    let mut body = area.shrink(6.);
    body.max.x = side.left() - 5.;
    let mut top = body;
    top.max.y = body.top() + 35.;
    let clear = Rect::from_min_size(top.min, Vec2::splat(32.));
    if button(ui, clear, Icon::Delete, "Clear Drawing", false)
        && s.selected().is_some_and(|l| !l.strokes.is_empty())
    {
        s.record_history();
        s.selected_mut().unwrap().strokes.clear();
        s.dirty = true;
    }
    top.min.x += 36.;
    ruler(ui, top, "Size", &mut s.brush_size, 1., 28., 0);
    body.min.y = top.bottom() + 4.;
    let mut color = s.brush_color.to_srgba_unmultiplied();
    if palette_grid(ui, body, &mut color) {
        s.sample_color = true;
    }
    s.brush_color = color_from_bytes(color);
}

fn camera_panel(ui: &mut egui::Ui, s: &mut EditorState, area: Rect) {
    let (left, mut main) = rail(ui, area);
    let mut side = area;
    side.min.x = area.right() - left.width();
    main.max.x = side.left() - 5.;
    let id = ui.make_persistent_id("camera-page");
    let mut page = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    for (i, (icon, name)) in [
        (Icon::ViewAngle, "Camera View"),
        (Icon::Aperture, "Focus Blur"),
        (Icon::Fog, "Fog"),
    ]
    .into_iter()
    .enumerate()
    {
        if button(ui, row(side, 3, i), icon, name, page == i) {
            page = i;
            ui.data_mut(|d| d.insert_temp(id, i));
        }
    }
    if button(ui, row(left, 4, 0), Icon::ArrowLeft, "Layer actions", false) {
        s.tab = InspectorTab::LayerActions;
        return;
    }
    let before = s.edit_snapshot(ui);
    let mut changed = false;
    let toggles = (s.focus_blur, s.fog, s.fog_settings);
    let title = row(main, 4, 0);
    match page {
        0 => {
            block(ui, title, |ui| {
                ui.label("Camera View");
            });
            let mut cone = row(main, 4, 1);
            cone.max.y = row(main, 4, 2).bottom();
            let p = theme::palette();
            let origin = cone.left_center() + Vec2::X * 24.;
            widgets::paint_icon(
                ui.painter(),
                Icon::Camera,
                Rect::from_center_size(cone.left_center() + Vec2::X * 10., Vec2::splat(19.)),
                p.text,
            );
            for sign in [-1., 1.] {
                ui.painter().line_segment(
                    [
                        origin,
                        cone.right_center() + Vec2::Y * sign * cone.height() * 0.46 * s.fov / 110.,
                    ],
                    Stroke::new(1., p.text),
                );
            }
            let degrees = Rect::from_center_size(cone.center(), Vec2::new(59., 26.));
            changed |= ui
                .put(
                    degrees,
                    egui::DragValue::new(&mut s.fov)
                        .suffix("°")
                        .speed(0.25)
                        .fixed_decimals(1)
                        .range(25.0..=110.),
                )
                .changed();
            changed |= ruler(
                ui,
                row(main, 4, 3),
                "Distance",
                &mut s.camera_distance,
                300.,
                1700.,
                0,
            );
        }
        1 => {
            block(ui, title, |ui| {
                widgets::toggle(ui, "Focus Blur", &mut s.focus_blur);
            });
            changed |= ruler(
                ui,
                row(main, 4, 1),
                "Focus Distance",
                &mut s.focus_distance,
                0.,
                2000.,
                0,
            );
            changed |= ruler(
                ui,
                row(main, 4, 2),
                "Depth of Field",
                &mut s.depth_of_field,
                0.,
                200.,
                0,
            );
            changed |= ruler(
                ui,
                row(main, 4, 3),
                "Blur Strength",
                &mut s.blur_strength,
                0.,
                10.,
                3,
            );
        }
        _ => {
            block(ui, title, |ui| {
                widgets::toggle(ui, "Fog", &mut s.fog);
            });
            let fog = &mut s.fog_settings;
            block(ui, row(main, 4, 1), |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Color").size(11.));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.color_edit_button_srgb(&mut fog.color);
                        ui.label(
                            egui::RichText::new(format!(
                                "{}  {}  {}",
                                fog.color[0], fog.color[1], fog.color[2]
                            ))
                            .size(10.),
                        );
                    });
                });
            });
            ruler(
                ui,
                row(main, 4, 2),
                "Near Distance",
                &mut fog.near,
                0.,
                fog.far - 1.,
                0,
            );
            ruler(
                ui,
                row(main, 4, 3),
                "Far Distance",
                &mut fog.far,
                fog.near + 1.,
                10000.,
                0,
            );
        }
    }
    if changed || toggles != (s.focus_blur, s.fog, s.fog_settings) {
        s.record_edit(ui, before);
    }
}
pub(super) fn shapes(ui: &mut egui::Ui, s: &mut EditorState, mut area: Rect, phone: bool) {
    let p = theme::palette();
    let pages = crate::shapes::PAGES;
    let id = ui.make_persistent_id("shape-page");
    let mut page = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    let mut list: Vec<_> = if phone {
        pages[page].to_vec()
    } else {
        pages.iter().flat_map(|v| v.iter().copied()).collect()
    };
    if phone {
        let mut dots = area;
        dots.min.y = dots.bottom() - 18.;
        area.max.y = dots.top();
        let span = dots.width().min(96.);
        dots = Rect::from_center_size(dots.center(), Vec2::new(span, dots.height()));
        for i in 0..pages.len() {
            let r = cell(dots, 4, i);
            ui.painter().circle_filled(
                r.center(),
                if i == page { 3. } else { 2. },
                if i == page { p.text } else { p.text_dim },
            );
            if ui.interact(r, id.with(i), Sense::click()).clicked() {
                page = i;
            }
        }
        let swipe = ui.interact(area, id.with("drag"), Sense::drag());
        // Drag-only areas receive drag_started at pointer-down, before there is motion.
        let origin = id.with("start");
        if swipe.drag_started() {
            if let Some(start) = swipe.interact_pointer_pos() {
                ui.data_mut(|d| d.insert_temp(origin, start));
            }
        }
        if swipe.drag_stopped() {
            if let (Some(start), Some(end)) = (
                ui.data_mut(|d| d.remove_temp::<Pos2>(origin)),
                swipe.interact_pointer_pos(),
            ) {
                let delta = end - start;
                if delta.x.abs() > delta.y.abs().max(26.) {
                    page = (page as i64 - delta.x.signum() as i64).clamp(0, pages.len() as i64 - 1)
                        as usize;
                }
            }
        }
        ui.data_mut(|d| d.insert_temp(id, page));
    } else {
        for (slot, index) in [0, 5, 10, 1, 6, 11, 2, 7, 12, 3, 8, 13, 4, 9, 14]
            .into_iter()
            .enumerate()
        {
            list[slot] = pages[0][index];
        }
    }
    let columns = if phone && list.len() == 9 { 3 } else { 5 };
    for (i, name) in list.into_iter().enumerate() {
        let r = cell(
            row(area, if phone { 3 } else { 11 }, i / columns),
            5,
            i % columns,
        );
        let resp = ui.interact(r, id.with(name), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r.shrink(1.), 5., p.surface_hover);
        }
        let size = Vec2::splat(r.width().min(r.height()) * 0.62);
        let pts: Vec<_> = crate::viewport::shape_local_points(size, name)
            .into_iter()
            .map(|pt| r.center() + pt.to_vec2())
            .collect();
        crate::shapes::paint(ui.painter(), &pts, p.text.gamma_multiply(0.8));
        if resp.on_hover_text(name).clicked() {
            add_timed_layer(
                s,
                LayerKind::Shape,
                name,
                Color32::from_rgb(23, 225, 225),
                0.45,
            );
            if name != "Rectangle" {
                let w = s.project.width as f32;
                let h = s.project.height as f32;
                let d = w.min(h) * 0.32;
                s.selected_mut().unwrap().scale = [d / w, d / h];
            }
            return;
        }
    }
}
fn tile(ui: &mut egui::Ui, r: Rect, icon: Icon, name: &str, active: bool) -> bool {
    let p = theme::palette();
    let resp = ui.interact(
        r,
        ui.make_persistent_id(("insert", name, r.min.x.to_bits())),
        Sense::click(),
    );
    if active || resp.hovered() {
        ui.painter().rect_filled(r, 4., p.panel);
    }
    let color = if active { p.accent } else { p.text };
    let multiline = name.contains('\n');
    let icon_size = (r.height() * 0.41).min(r.width() * 0.44).min(27.);
    widgets::paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(
            r.center() - Vec2::Y * if multiline { 11. } else { 7. },
            Vec2::splat(icon_size),
        ),
        color,
    );
    ui.painter_at(r).text(
        r.center() + Vec2::Y * (icon_size * 0.52),
        Align2::CENTER_CENTER,
        name,
        theme::font_medium((r.width() * 0.16).clamp(8., 11.)),
        color,
    );
    resp.clicked()
}
fn add(ui: &mut egui::Ui, s: &mut EditorState, area: Rect) {
    let p = theme::palette();
    let w = (area.width() / 6.).clamp(40., 69.);
    let mut side = area;
    side.min.x = side.right() - w;
    let mut top = area;
    top.max.x = side.left();
    top.max.y = area.top() + (area.height() * 0.23).clamp(42., 60.);
    let mut body = Rect::from_min_max(top.left_bottom(), side.left_bottom());
    ui.painter().rect_filled(area, 9., p.surface);
    ui.painter().rect_filled(body, 0., p.panel_alt);
    for (i, (tab, icon, label)) in [
        (AddSubTab::Shape, Icon::EditShape, "Shape"),
        (AddSubTab::Media, Icon::Media, "Media"),
        (AddSubTab::Audio, Icon::Music, "Audio"),
        (AddSubTab::Object, Icon::Null, "Object"),
        (AddSubTab::Template, Icon::Template, "Template"),
    ]
    .into_iter()
    .enumerate()
    {
        if tile(ui, cell(top, 5, i), icon, label, s.add_tab == tab) {
            s.add_tab = tab;
        }
    }
    for (i, (icon, name)) in [
        (
            Icon::Drawing,
            if w >= 52. {
                "Freehand\nDrawing"
            } else {
                "Draw"
            },
        ),
        (
            Icon::Polygon,
            if w >= 52. {
                "Vector\nDrawing"
            } else {
                "Vector"
            },
        ),
        (Icon::Text, "Text"),
    ]
    .into_iter()
    .enumerate()
    {
        if tile(ui, row(side, 4, i), icon, name, false) {
            insert_tool(s, icon);
            return;
        }
    }
    if button(ui, row(side, 4, 3), Icon::Close, "Close Add", false) {
        s.select_layer(None);
        return;
    }
    body = body.shrink2(Vec2::new(7., 1.));
    match s.add_tab {
        AddSubTab::Shape => shapes(ui, s, body, true),
        AddSubTab::Object => {
            let w = body.width().min(210.);
            let grid = Rect::from_center_size(body.center(), Vec2::new(w, body.height().min(170.)));
            for (i, (icon, label, kind)) in [
                (Icon::Camera, "Camera", LayerKind::Camera),
                (Icon::Null, "Null", LayerKind::Null),
                (Icon::Group, "Empty Group", LayerKind::Group),
            ]
            .into_iter()
            .enumerate()
            {
                if tile(ui, cell(row(grid, 2, i / 2), 2, i % 2), icon, label, false) {
                    match kind {
                        LayerKind::Group => s.create_empty_group(),
                        LayerKind::Null => {
                            s.add_layer(kind, label, label, kind.timeline_color());
                            s.tab = InspectorTab::Transform;
                        }
                        _ => {
                            add_timed_layer(s, kind, label, kind.timeline_color(), 0.5);
                            s.tab = InspectorTab::Camera;
                        }
                    }
                }
            }
            if tile(
                ui,
                cell(row(grid, 2, 1), 2, 1),
                Icon::Star,
                "Template",
                false,
            ) {
                s.add_tab = AddSubTab::Template;
            }
        }
        _ => block(ui, body.shrink(5.), |ui| {
            egui::ScrollArea::vertical()
                .id_salt(s.add_tab as u8)
                .show(ui, |ui| add_layer(ui, s));
        }),
    }
}
