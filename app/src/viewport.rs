use crate::motion_effects as fx;
use crate::state::{
    fill_preview_key, BlendMode, BorderPosition, DrawTool, EditorState, FillMediaFit, FillMode,
    GradientStop, GradientType, Layer, LayerKind, LayerStroke, ViewportDrag, ViewportGestureKind,
};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};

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
    p_area.rect_filled(area, 0.0, palette.viewport);
    let phone = crate::mobile::stacked(ui.ctx().content_rect().size());
    // A portrait-to-landscape resize must never leave a second desktop rail
    // or an invisible 52-point strip intercepting canvas gestures.
    let tools = phone && state.stage_tools;
    let mut side = area;
    side.min.x = side.right() - 52.;
    if !phone && state.show_grid {
        draw_workspace_grid(&p_area, area);
    }
    let aspect = state.project.width as f32 / state.project.height.max(1) as f32;
    let frame = if phone {
        fit_stage(area, aspect, 0.)
    } else {
        fit_stage(area, REFERENCE_STAGE_ASPECT, 8.0)
    };
    let zoom = state.zoom_pct as f32 / 100.;
    let scene = Rect::from_center_size(frame.center(), frame.size() * zoom);
    let stage = fit_stage(scene, aspect, 0.0);
    let clip = ui.clip_rect();
    ui.set_clip_rect(clip.intersect(frame));
    let frame_painter = ui.painter_at(frame);
    frame_painter.rect_filled(frame, 0.0, palette.stage);
    let background = crate::state::background(&state.project)
        .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a));
    if let Some(color) = background {
        frame_painter.rect_filled(stage, 0.0, color);
    }
    if state.show_grid {
        draw_stage_grid(&frame_painter, frame);
    }
    let p = ui.painter_at(stage);

    // Live motion blur (visible when enabled): sample a few subframes.
    let mb_samples = if state.motion_blur_samples > 1 {
        (state.motion_blur_samples as usize).min(3)
    } else {
        1
    };
    if mb_samples <= 1 {
        let rig = crate::rig::Frame::preview(state);
        draw_layer_tree(
            &p,
            stage,
            &state.layers,
            state.playhead_sec,
            false,
            &state.image_previews,
            &rig,
            state.effective_preview_scale(),
        );
    } else {
        let base = state.playhead_sec;
        let dt = 0.5 / state.fps().max(1.);
        let saved_layers = state.layers.clone();
        let saved_playhead = state.playhead_sec;
        let alpha = 1.0 / mb_samples as f32;
        for i in 0..mb_samples {
            let t = (base - dt * 0.5 + dt * (i as f32 + 0.5) / mb_samples as f32).max(0.0);
            state.seek(t);
            let rig = crate::rig::Frame::preview(state);
            let mut gp = p.clone();
            gp.multiply_opacity(alpha);
            draw_layer_tree(
                &gp,
                stage,
                &state.layers,
                state.playhead_sec,
                false,
                &state.image_previews,
                &rig,
                state.effective_preview_scale(),
            );
        }
        state.layers = saved_layers;
        state.playhead_sec = saved_playhead;
    }
    let rig = crate::rig::Frame::preview(state);

    let drawing_mode = state.tab == crate::state::InspectorTab::Drawing;
    let drawing_target = drawing_mode
        && state
            .selected()
            .is_some_and(|layer| layer.kind == LayerKind::Drawing);
    if state.active_layers().is_empty()
        && !phone
        && state.tab == crate::state::InspectorTab::ColorFill
    {
        p.text(
            stage.center(),
            Align2::CENTER_CENTER,
            "Select a layer in the timeline to edit Color & Fill",
            theme::font_medium(12.0),
            palette.text_muted,
        );
    }
    let stage_response = ui.interact(
        stage.intersect(if tools {
            Rect::from_min_max(area.min, side.left_bottom())
        } else {
            area
        }),
        ui.make_persistent_id("stage"),
        Sense::click_and_drag(),
    );
    if let Some(touch) = ui.input(|i| i.multi_touch()) {
        if area.contains(touch.center_pos) {
            state.zoom_pct = ((state.zoom_pct as f32 * touch.zoom_delta)
                .round()
                .clamp(40., 300.)) as u16;
            state.viewport_drag = None;
            ui.set_clip_rect(clip);
            return;
        }
    }
    if state.sample_color
        && ((!drawing_target
            && !crate::text_tool::editing(state)
            && state.tab != crate::state::InspectorTab::ColorFill)
            || ui.input(|i| i.key_pressed(egui::Key::Escape)))
    {
        state.sample_color = false;
    }
    if state.sample_color && stage_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    let mut snap_guides = [None, None];
    let sampling = state.sample_color;
    let editing_points = crate::vector::editing(state);
    let text_entry =
        crate::mobile::stacked(ui.ctx().content_rect().size()) && crate::text_tool::editing(state);
    let effect_drag = crate::inspector::effect_panel::stage(ui, state, stage, &stage_response);
    if editing_points {
        crate::vector::stage(state, stage, &rig, &stage_response, &p);
    } else if !effect_drag && (!drawing_mode || sampling) {
        let pointer = stage_response.interact_pointer_pos();
        if stage_response.clicked() && (!text_entry || sampling) {
            let target = pointer.and_then(|point| {
                state.active_layers().iter().find(|layer| {
                    layer_contains_point(layer, stage, point, &rig, state.playhead_sec, false)
                })
            });
            if state.sample_color {
                let color = pointer
                    .and_then(|pos| {
                        state.active_layers().iter().find_map(|layer| {
                            sample_pixel(layer, stage, pos, &rig, state.playhead_sec, false)
                        })
                    })
                    .unwrap_or(background.unwrap_or(palette.stage));
                if drawing_target {
                    state.brush_color = color;
                } else if state.selected().is_some() {
                    let t = state.playhead_sec;
                    let eps = 0.5 / state.fps();
                    state.record_history();
                    if let Some(l) = state.selected_mut() {
                        l.color = color.to_srgba_unmultiplied();
                        if let Some(key) = l
                            .color_keyframes
                            .iter_mut()
                            .find(|k| (k.time_sec - t).abs() < eps)
                        {
                            key.color = l.color;
                        }
                        if l.kind == LayerKind::Drawing {
                            for stroke in &mut l.strokes {
                                stroke.color = l.color;
                            }
                        }
                        l.fill_mode = FillMode::Solid;
                    }
                    state.dirty = true;
                }
                state.sample_color = false;
            } else if let Some(layer) = target {
                let id = layer.id.clone();
                let mods = ui.input(|i| i.modifiers);
                if mods.shift
                    || mods.command
                    || mods.ctrl
                    || state.is_multi()
                    || state.selected_layer.as_deref() != Some(&id)
                {
                    state.pick_layer(&id, mods);
                }
            } else if !state.is_multi() {
                state.select_layer(None);
            }
        }
        if !sampling && stage_response.drag_started() {
            if let Some(pointer) = ui.input(|i| i.pointer.press_origin()).or(pointer) {
                // Only the visible crosshair itself takes priority over artwork.
                let guide = state.selected().filter(|l| {
                    !state.camera_view
                        && l.kind == LayerKind::Camera
                        && l.visible
                        && (l.start_sec..l.end_sec).contains(&state.playhead_sec)
                        && stage.lerp_inside(l.position).distance(pointer) <= 18.
                });
                let target = guide.or_else(|| {
                    state.active_layers().iter().find(|l| {
                        (!text_entry || Some(&l.id) == state.selected_layer.as_ref())
                            && layer_contains_point(
                                l,
                                stage,
                                pointer,
                                &rig,
                                state.playhead_sec,
                                false,
                            )
                    })
                });
                if let Some(id) = target.map(|l| l.id.clone()) {
                    if state.selected_layer.as_ref() != Some(&id) {
                        state.select_layer(Some(id));
                    }
                    let local = rig.unmap(
                        state.selected_layer.as_deref().unwrap_or_default(),
                        stage,
                        pointer,
                    );
                    begin_viewport_drag(state, stage, local, ViewportGestureKind::Move);
                }
            }
        }
        if stage_response.dragged() {
            if let Some(pointer) = pointer {
                let shift = ui.ctx().input(|input| input.modifiers.shift);
                let local = rig.unmap(
                    state.selected_layer.as_deref().unwrap_or_default(),
                    stage,
                    pointer,
                );
                snap_guides = update_viewport_drag(state, stage, local, shift);
            }
        }
        if stage_response.drag_stopped() {
            state.viewport_drag = None;
        }
    }
    if drawing_target && !sampling {
        let drawing_id = state.selected_layer.clone().unwrap_or_default();
        let local = |pos| rig.unmap(&drawing_id, stage, pos);
        if stage_response.drag_started() || stage_response.clicked() {
            if let Some(pointer) = stage_response.interact_pointer_pos() {
                // egui waits for a drag threshold. Keep the point where the
                // pointer actually went down as well as the current position.
                let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
                let normalized = to_normalized(stage, local(origin));
                state.record_history();
                let draw_tool = state.draw_tool;
                let brush_size = state.brush_size
                    * if draw_tool == DrawTool::Brush {
                        1.8
                    } else {
                        1.0
                    };
                let brush_color = state.brush_color;
                if let Some(layer) = state
                    .selected_mut()
                    .filter(|_| draw_tool != DrawTool::Smudge)
                {
                    if draw_tool == DrawTool::Eraser {
                        erase_near(layer, normalized, brush_size / stage.height().max(1.0));
                    } else {
                        layer.strokes.push(LayerStroke {
                            points: vec![normalized],
                            color: brush_color.to_srgba_unmultiplied(),
                            size: brush_size / stage.height().max(1.0),
                        });
                    }
                    state.dirty = true;
                }
            }
        }
        if stage_response.dragged() || stage_response.drag_stopped() {
            if let Some(pointer) = stage_response.interact_pointer_pos() {
                let normalized = to_normalized(stage, local(pointer));
                let draw_tool = state.draw_tool;
                let brush_size = state.brush_size;
                if draw_tool == DrawTool::Smudge {
                    let delta = local(pointer) - local(pointer - ui.input(|i| i.pointer.delta()));
                    let radius = (brush_size * 2.5).max(12.0);
                    if let Some(l) = state.selected_mut() {
                        for pt in l.strokes.iter_mut().flat_map(|s| s.points.iter_mut()) {
                            let dist = Vec2::new(
                                (pt[0] - normalized[0]) * stage.width(),
                                (pt[1] - normalized[1]) * stage.height(),
                            )
                            .length();
                            let amount = (1.0 - dist / radius).max(0.0);
                            pt[0] += delta.x / stage.width() * amount;
                            pt[1] += delta.y / stage.height() * amount;
                        }
                    }
                } else if draw_tool == DrawTool::Eraser {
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

    draw_selection_controls(
        ui,
        state,
        stage,
        drawing_mode || editing_points,
        snap_guides,
        &rig,
    );

    frame_painter.rect_stroke(
        frame,
        0.0,
        Stroke::new(1.0, Color32::from_white_alpha(34)),
        egui::StrokeKind::Inside,
    );
    ui.set_clip_rect(clip);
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
        fit_badge.shrink(4.0),
        if state.zoom_pct == 100 {
            palette.text
        } else {
            palette.accent
        },
    );
    if response
        .on_hover_text(if phone {
            "Preview tools"
        } else {
            "Fit composition"
        })
        .clicked()
    {
        if phone {
            state.stage_tools = !state.stage_tools;
        } else {
            state.zoom_pct = 100;
        }
    }
    if tools {
        crate::preview::rail(ui, state, side);
    }
    if phone && state.zoom_pct != 100 {
        ui.painter_at(area).text(
            fit_badge.right_center() + Vec2::X * 5.,
            Align2::LEFT_CENTER,
            format!("{}%", state.zoom_pct),
            theme::font_semibold(11.),
            palette.text,
        );
    }
}

// Evaluate a displaced outline in normalized local coordinates so the
// preview and SVG use the same samples at every output resolution.
fn displaced_outline(layer: &Layer, size: Vec2, frame: f32) -> Option<Vec<Pos2>> {
    if layer.kind != LayerKind::Shape
        || layer.fill_mode != FillMode::Solid
        || layer.vector.is_some()
    {
        return None;
    }
    let e = fx::active(layer, "turbulentdisplace")?;
    let amplitude = fx::value(e, "strength", frame, 0.25).clamp(0., 1.) * e.strength * 0.28;
    let scale = fx::value(e, "scale", frame, 1.).clamp(0.1, 5.) * 3.;
    let phase = fx::value(e, "evolution", frame, 0.) + fx::value(e, "seed", frame, 0.) * 13.;
    let points = shape_local_points(Vec2::splat(1.), &layer.shape);
    let steps = 96usize.div_ceil(points.len());
    let mut result = Vec::new();
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        for k in 0..steps {
            let v = a.lerp(*b, k as f32 / steps as f32).to_vec2();
            let n = exoalight_shared::easing::simplex_noise2(
                (v.x * scale + phase) as f64,
                (v.y * scale - phase * 0.5) as f64,
                true,
            ) as f32;
            result.push((v * size * (1. + n * amplitude)).to_pos2());
        }
    }
    Some(result)
}

fn draw_art(
    painter: &egui::Painter,
    stage: Rect,
    layer: &Layer,
    previews: &std::collections::HashMap<String, (egui::TextureHandle, [u32; 2])>,
    time: f32,
    rig: &crate::rig::Frame,
    preview_scale: f32,
) {
    let fps = rig.fps;
    let size = stage.size() * Vec2::from(layer.scale).abs();
    let center = layer_bounds(stage, layer).center();
    let elapsed = time - layer.start_sec;
    let [r, g, b, a] = fx::fill(layer, elapsed * fps);
    let color = Color32::from_rgba_unmultiplied(
        r,
        g,
        b,
        (a as f32 * layer.opacity.clamp(0., 1.)).round() as u8,
    );
    if layer.kind == LayerKind::Shape {
        if let Some(e) = fx::active(layer, "particles") {
            for particle in fx::particles(e, elapsed * fps, elapsed) {
                let pos = world_point(center, (particle.uv * size).to_pos2(), layer.rotation);
                painter.circle_filled(
                    pos,
                    particle.radius * size.min_elem(),
                    particle.color.gamma_multiply(layer.opacity),
                );
            }
            return;
        }
        if let Some(points) = displaced_outline(layer, size, elapsed * fps) {
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(center, color);
            for (i, &pt) in points.iter().enumerate() {
                mesh.colored_vertex(world_point(center, pt, layer.rotation), color);
                mesh.add_triangle(0, 1 + i as u32, 1 + ((i + 1) % points.len()) as u32);
            }
            painter.add(Shape::mesh(mesh));
            return;
        }
    }
    let blur = fx::active(layer, "boxblur").map_or(0., |e| {
        fx::value(e, "strength", elapsed * fps, 0.15) * e.strength
    });
    let lens = rig.depth_effect(layer);
    let radius = blur.clamp(0., 1.).hypot(lens.blur * 0.5) * stage.size().min_elem() * 0.08;
    let pixels = crate::pixel_effects::needed(layer);
    if pixels || radius > 0. || lens.fog.is_some() {
        mesh_pass(
            painter,
            || draw_layer(painter, stage, layer, previews, color),
            |mut mesh| {
                // Premultiplied fog keeps transparent margins and text edges clear.
                if let Some((rgb, amount)) = lens.fog {
                    for vertex in &mut mesh.vertices {
                        let mut rgba = vertex.color.to_array();
                        for i in 0..3 {
                            let target = rgb[i] as f32 * rgba[3] as f32 / 255.;
                            rgba[i] =
                                (rgba[i] as f32 * (1. - amount) + target * amount).round() as u8;
                        }
                        vertex.color =
                            Color32::from_rgba_premultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
                    }
                }
                if pixels || radius >= 0.5 {
                    crate::export::raster_effects_scaled(
                        painter.ctx(),
                        mesh,
                        radius,
                        &layer.id,
                        Some((layer, elapsed * fps)),
                        preview_scale,
                    )
                } else {
                    mesh
                }
            },
        );
    } else {
        draw_layer(painter, stage, layer, previews, color);
    }
}

pub(crate) fn draw_layer_tree(
    painter: &egui::Painter,
    stage: Rect,
    layers: &[Layer],
    playhead_sec: f32,
    camera_view: bool,
    previews: &std::collections::HashMap<String, (egui::TextureHandle, [u32; 2])>,
    rig: &crate::rig::Frame,
    preview_scale: f32,
) {
    use crate::state::GroupMode;
    for layer in layers.iter().rev() {
        if !layer.visible
            || crate::audio::is_audio(layer)
            || playhead_sec < layer.start_sec
            || playhead_sec >= layer.end_sec
            || (!camera_view && layer.kind == LayerKind::Camera)
        {
            continue;
        }
        if !layer.is_group {
            if layer.kind == LayerKind::Null {
                continue;
            }
            let mut faded;
            let painter = if let Some(e) = fx::active(layer, "fade") {
                let t = playhead_sec - layer.start_sec;
                let fade = |id, seconds: f32| {
                    let duration = fx::value(e, id, t * rig.fps, 0.5);
                    if duration <= 0. {
                        1.
                    } else {
                        (seconds / duration).clamp(0., 1.)
                    }
                };
                let alpha = fade("fadeIn", t).min(fade("fadeOut", layer.end_sec - playhead_sec));
                faded = painter.clone();
                faded.multiply_opacity(1. - (1. - alpha) * e.strength.clamp(0., 1.));
                &faded
            } else {
                painter
            };
            if layer.skew_x == 0.0 && layer.skew_y == 0.0 && !rig.active(&layer.id) {
                draw_art(painter, stage, layer, previews, playhead_sec, rig, preview_scale);
            } else {
                let center = layer_bounds(stage, layer).center();
                mesh_pass(
                    painter,
                    || draw_art(painter, stage, layer, previews, playhead_sec, rig, preview_scale),
                    |mut mesh| {
                        for vertex in &mut mesh.vertices {
                            vertex.pos =
                                rig.map(layer, stage, skew_point(layer, center, vertex.pos));
                        }
                        mesh
                    },
                );
            }
            continue;
        }
        let mut group = painter.clone();
        group.multiply_opacity(layer.opacity.clamp(0.0, 1.0));
        if layer.group_mode == GroupMode::Normal {
            draw_layer_tree(
                &group,
                stage,
                &layer.children,
                playhead_sec,
                camera_view,
                previews,
                rig,
                preview_scale,
            );
            continue;
        }
        let Some((stencil, contents)) = layer.children.split_first() else {
            continue;
        };
        let exclude = layer.group_mode == GroupMode::Exclude;
        let mask = mask_regions(stencil, stage, playhead_sec, camera_view, previews, rig);
        if mask.is_empty() {
            if exclude {
                draw_layer_tree(
                    &group,
                    stage,
                    contents,
                    playhead_sec,
                    camera_view,
                    previews,
                    rig,
                    preview_scale,
                );
            }
            continue;
        }
        mesh_pass(
            painter,
            || {
                draw_layer_tree(
                    &group,
                    stage,
                    contents,
                    playhead_sec,
                    camera_view,
                    previews,
                    rig,
                    preview_scale,
                )
            },
            |mesh| clip_mesh(mesh, stage, stencil, &mask, exclude, rig),
        );
    }
}

// Consume only the current layer's paint commands. Tessellation keeps text,
// strokes, gradients and texture UVs when a parent clips a nested composition.
fn mesh_pass(
    painter: &egui::Painter,
    paint: impl FnOnce(),
    map: impl Fn(egui::Mesh) -> egui::Mesh,
) {
    let ctx = painter.ctx();
    let id = painter.layer_id();
    let first = ctx.graphics_mut(|g| g.entry(id).next_idx().0);
    paint();
    let shapes = ctx.graphics_mut(|g| {
        let list = g.entry(id);
        let mut shapes = Vec::new();
        for i in first..list.next_idx().0 {
            list.mutate_shape(egui::layers::ShapeIdx(i), |entry| {
                if !matches!(entry.shape, Shape::Noop) {
                    shapes.push(egui::epaint::ClippedShape::new(
                        entry.clip_rect,
                        std::mem::replace(&mut entry.shape, Shape::Noop),
                    ));
                }
            });
        }
        shapes
    });
    for primitive in ctx.tessellate(shapes, ctx.pixels_per_point()) {
        if let egui::epaint::Primitive::Mesh(input) = primitive.primitive {
            let mesh = map(input);
            if !mesh.indices.is_empty() {
                egui::Painter::new(ctx.clone(), id, primitive.clip_rect).add(Shape::mesh(mesh));
            }
        }
    }
}

pub(crate) fn skew_point(layer: &Layer, center: Pos2, point: Pos2) -> Pos2 {
    let offset = point - center;
    center
        + Vec2::new(
            offset.x + offset.y * layer.skew_x.clamp(-75.0, 75.0).to_radians().tan(),
            offset.y + offset.x * layer.skew_y.clamp(-75.0, 75.0).to_radians().tan(),
        )
}

type Regions = Vec<Vec<Pos2>>;

fn cut_regions(subject: Regions, mask: &Regions, exclude: bool) -> Regions {
    let mut out = Vec::new();
    for polygon in subject {
        if exclude {
            let mut remaining = vec![polygon];
            for clip in mask {
                remaining = remaining
                    .into_iter()
                    .flat_map(|part| subtract_convex_polygon(&part, clip))
                    .collect();
            }
            out.extend(remaining);
        } else {
            for clip in mask {
                let part = intersect_convex_polygons(&polygon, clip);
                if part.len() >= 3 {
                    out.push(part);
                }
            }
        }
    }
    out
}

fn mask_regions(
    layer: &Layer,
    stage: Rect,
    time: f32,
    camera: bool,
    previews: &std::collections::HashMap<String, (egui::TextureHandle, [u32; 2])>,
    rig: &crate::rig::Frame,
) -> Regions {
    use crate::state::GroupMode;
    if !layer_has_renderable_content(layer, time, camera, previews) {
        return Vec::new();
    }
    if !layer.is_group {
        if let Some(v) = &layer.vector {
            let center = layer_bounds(stage, layer).center();
            let paths = v.outlines(stage.size() * Vec2::from(layer.scale).abs());
            let mut regions = vec![];
            crate::shapes::strips(paths.iter().map(Vec::as_slice), |quad| {
                let poly = quad.map(|pt| {
                    rig.map(
                        layer,
                        stage,
                        skew_point(layer, center, world_point(center, pt, layer.rotation)),
                    )
                });
                regions.push(poly.to_vec());
            });
            return regions;
        }
        let points: Vec<_> = layer_polygon(stage, layer)
            .into_iter()
            .map(|p| rig.map(layer, stage, p))
            .collect();
        if matches!(layer.shape.as_str(), "Star" | "Cross" | "Pie" | "Arrow") {
            let center = rig.map(layer, stage, layer_bounds(stage, layer).center());
            return points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .map(|(&a, &b)| vec![center, a, b])
                .filter(|t| cross(t[1] - center, t[2] - center).abs() > 0.001)
                .collect();
        }
        return vec![points];
    }
    let (stencil, children) = if layer.group_mode == GroupMode::Normal {
        (None, layer.children.as_slice())
    } else if let Some((first, rest)) = layer.children.split_first() {
        (Some(first), rest)
    } else {
        return vec![];
    };
    let mut union = Vec::new();
    for child in children {
        let parts = mask_regions(child, stage, time, camera, previews, rig);
        let unique = cut_regions(parts, &union, true);
        union.extend(unique);
    }
    if let Some(first) = stencil {
        cut_regions(
            union,
            &mask_regions(first, stage, time, camera, previews, rig),
            layer.group_mode == GroupMode::Exclude,
        )
    } else {
        union
    }
}

fn clip_mesh(
    input: egui::Mesh,
    stage: Rect,
    stencil: &Layer,
    mask: &Regions,
    exclude: bool,
    rig: &crate::rig::Frame,
) -> egui::Mesh {
    let mut out = egui::Mesh::with_texture(input.texture_id);
    for tri in input.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|i| input.vertices[tri[i] as usize]);
        let u = b.pos - a.pos;
        let v = c.pos - a.pos;
        let det = cross(u, v);
        if det.abs() < 0.00001 {
            continue;
        }
        let subject = vec![a.pos, b.pos, c.pos];
        let mut append = |piece: Vec<Pos2>, inside: bool| {
            if piece.len() < 3 {
                return;
            }
            let first = out.vertices.len() as u32;
            for &pos in &piece {
                let d = pos - a.pos;
                let t = cross(d, v) / det;
                let w = cross(u, d) / det;
                let alpha = if !inside {
                    1.0
                } else {
                    let coverage = if stencil.is_group {
                        stencil.opacity
                    } else {
                        layer_fill_alpha_at(stage, stencil, rig.unmap(&stencil.id, stage, pos))
                    };
                    if exclude {
                        1.0 - coverage
                    } else {
                        coverage
                    }
                };
                let channel = |i: usize| {
                    ((a.color[i] as f32 * (1.0 - t - w)
                        + b.color[i] as f32 * t
                        + c.color[i] as f32 * w)
                        * alpha)
                        .round() as u8
                };
                let color = Color32::from_rgba_premultiplied(
                    channel(0),
                    channel(1),
                    channel(2),
                    channel(3),
                );
                out.vertices.push(egui::epaint::Vertex {
                    pos,
                    uv: a.uv + (b.uv - a.uv) * t + (c.uv - a.uv) * w,
                    color,
                });
            }
            for i in 1..piece.len() as u32 - 1 {
                out.add_triangle(first, first + i, first + i + 1);
            }
        };
        if exclude {
            for part in cut_regions(vec![subject.clone()], mask, true) {
                append(part, false);
            }
        }
        if !exclude
            || stencil.opacity < 1.0
            || stencil.color[3] < 255
            || stencil.fill_mode == FillMode::Gradient
        {
            for part in cut_regions(vec![subject], mask, false) {
                append(part, true);
            }
        }
    }
    out
}

fn layer_polygon(stage: Rect, layer: &Layer) -> Vec<Pos2> {
    let center = Pos2::new(
        stage.left() + layer.position[0] * stage.width(),
        stage.top() + layer.position[1] * stage.height(),
    );
    let size = Vec2::new(
        layer.scale[0].abs() * stage.width(),
        layer.scale[1].abs() * stage.height(),
    );
    shape_local_points(size, &layer.shape)
        .into_iter()
        .map(|point| skew_point(layer, center, world_point(center, point, layer.rotation)))
        .collect()
}

fn polygon_orientation(points: &[Pos2]) -> f32 {
    let twice_area = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .take(points.len())
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum::<f32>();
    twice_area.signum()
}

fn clip_polygon_half_plane(
    points: &[Pos2],
    start: Pos2,
    end: Pos2,
    orientation: f32,
    keep_inside: bool,
) -> Vec<Pos2> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut output = Vec::new();
    let mut previous = *points.last().unwrap_or(&points[0]);
    let is_inside = |point: Pos2| {
        let distance = cross(end - start, point - start) * orientation;
        if keep_inside {
            distance >= -f32::EPSILON
        } else {
            distance <= f32::EPSILON
        }
    };
    let mut previous_inside = is_inside(previous);
    for current in points {
        let current_inside = is_inside(*current);
        if current_inside != previous_inside {
            let direction = *current - previous;
            let edge = end - start;
            let denominator = cross(direction, edge);
            if denominator.abs() > f32::EPSILON {
                let t = cross(start - previous, edge) / denominator;
                output.push(previous + direction * t.clamp(0.0, 1.0));
            }
        }
        if current_inside {
            output.push(*current);
        }
        previous = *current;
        previous_inside = current_inside;
    }
    output
}

fn cross(left: Vec2, right: Vec2) -> f32 {
    left.x * right.y - left.y * right.x
}

fn intersect_convex_polygons(subject: &[Pos2], clip: &[Pos2]) -> Vec<Pos2> {
    let orientation = polygon_orientation(clip);
    let mut output = subject.to_vec();
    for (start, end) in clip
        .iter()
        .zip(clip.iter().cycle().skip(1))
        .take(clip.len())
    {
        output = clip_polygon_half_plane(&output, *start, *end, orientation, true);
        if output.is_empty() {
            break;
        }
    }
    output
}

fn subtract_convex_polygon(subject: &[Pos2], clip: &[Pos2]) -> Vec<Vec<Pos2>> {
    let orientation = polygon_orientation(clip);
    let mut remaining = subject.to_vec();
    let mut outside_parts = Vec::new();
    for (start, end) in clip
        .iter()
        .zip(clip.iter().cycle().skip(1))
        .take(clip.len())
    {
        let outside = clip_polygon_half_plane(&remaining, *start, *end, orientation, false);
        let inside = clip_polygon_half_plane(&remaining, *start, *end, orientation, true);
        if outside.len() >= 3 {
            outside_parts.push(outside);
        }
        remaining = inside;
        if remaining.len() < 3 {
            break;
        }
    }
    outside_parts
}

// Decode a source only for an eyedropper click. Texture handles stay shared
// between snapshots and no second copy of full-resolution pixels is retained.
fn sample_pixel(
    layer: &Layer,
    stage: Rect,
    pos: Pos2,
    rig: &crate::rig::Frame,
    time: f32,
    camera: bool,
) -> Option<Color32> {
    use image::GenericImageView;
    if !layer_contains_point(layer, stage, pos, rig, time, camera) {
        return None;
    }
    if layer.is_group {
        let skip = usize::from(layer.group_mode != crate::state::GroupMode::Normal);
        return layer
            .children
            .iter()
            .skip(skip)
            .find_map(|child| sample_pixel(child, stage, pos, rig, time, camera));
    }
    let pos = rig.unmap(&layer.id, stage, pos);
    let (u, v) = layer_uv(stage, layer, pos);
    if layer.kind == LayerKind::Media || layer.fill_mode == FillMode::Media {
        let (source, fit) = if layer.kind == LayerKind::Media {
            (layer.source.as_deref()?, layer.media_display.fit)
        } else {
            (layer.fill_media_source.as_deref()?, layer.fill_media_fit)
        };
        let image = crate::inspector::decode_fill_source(source).ok()?;
        let dims = [image.width(), image.height()];
        if dims.contains(&0) {
            return None;
        }
        let size = Vec2::new(
            stage.width() * layer.scale[0].abs(),
            stage.height() * layer.scale[1].abs(),
        );
        let (u, v) = if layer.kind == LayerKind::Media {
            (
                if layer.media_display.flip_x {
                    1. - u
                } else {
                    u
                },
                if layer.media_display.flip_y {
                    1. - v
                } else {
                    v
                },
            )
        } else {
            (u, v)
        };
        let uv = match fit {
            FillMediaFit::Stretch => Pos2::new(u, v),
            FillMediaFit::Cover => cover_uv(size, &dims).lerp_inside(Vec2::new(u, v)),
            FillMediaFit::Contain => {
                let fit = fit_image_size(size, &dims).max(Vec2::splat(1.));
                Pos2::new(
                    0.5 + (u - 0.5) * size.x / fit.x,
                    0.5 + (v - 0.5) * size.y / fit.y,
                )
            }
        };
        if !(0.0..=1.0).contains(&uv.x) || !(0.0..=1.0).contains(&uv.y) {
            return None;
        }
        let [r, g, b, a] = image
            .get_pixel(
                (uv.x * (dims[0] - 1) as f32).round() as u32,
                (uv.y * (dims[1] - 1) as f32).round() as u32,
            )
            .0;
        return (a > 0).then(|| Color32::from_rgba_unmultiplied(r, g, b, a));
    }
    if layer.fill_mode == FillMode::Gradient {
        return Some(gradient_color_at(
            &layer.gradient_stops,
            layer.gradient_type,
            layer.gradient_angle,
            u,
            v,
            1.,
        ));
    }
    let [r, g, b, a] = layer.color;
    Some(Color32::from_rgba_unmultiplied(r, g, b, a))
}

fn layer_uv(stage: Rect, layer: &Layer, point: Pos2) -> (f32, f32) {
    let [u, v] = unbounded_uv(stage, layer, point);
    (u.clamp(0., 1.), v.clamp(0., 1.))
}
pub(crate) fn unbounded_uv(stage: Rect, layer: &Layer, point: Pos2) -> [f32; 2] {
    let center = Pos2::new(
        stage.left() + layer.position[0] * stage.width(),
        stage.top() + layer.position[1] * stage.height(),
    );
    let size = Vec2::new(
        layer.scale[0].abs() * stage.width(),
        layer.scale[1].abs() * stage.height(),
    );
    let delta = point - center;
    let x = layer.skew_x.clamp(-75., 75.).to_radians().tan();
    let y = layer.skew_y.clamp(-75., 75.).to_radians().tan();
    let determinant = 1. - x * y;
    let delta = if determinant.abs() > 1e-5 {
        Vec2::new(delta.x - x * delta.y, delta.y - y * delta.x) / determinant
    } else {
        delta
    };
    let (sin, cos) = layer.rotation.to_radians().sin_cos();
    let local = Vec2::new(delta.x * cos + delta.y * sin, delta.y * cos - delta.x * sin);
    [
        local.x / size.x.max(1.) + 0.5,
        local.y / size.y.max(1.) + 0.5,
    ]
}

fn layer_fill_alpha_at(stage: Rect, layer: &Layer, point: Pos2) -> f32 {
    if layer.opacity <= 0.0 {
        return 0.0;
    }
    match layer.fill_mode {
        FillMode::None => 0.0,
        FillMode::Solid => f32::from(layer.color[3]) / 255.0 * layer.opacity.clamp(0.0, 1.0),
        FillMode::Gradient => {
            let (u, v) = layer_uv(stage, layer, point);
            f32::from(
                gradient_color_at(
                    &layer.gradient_stops,
                    layer.gradient_type,
                    layer.gradient_angle,
                    u,
                    v,
                    layer.opacity,
                )
                .a(),
            ) / 255.0
        }
        FillMode::Media => layer.opacity.clamp(0.0, 1.0),
    }
}

fn layer_bounds(stage: Rect, layer: &Layer) -> Rect {
    let center = Pos2::new(
        stage.left() + layer.position[0] * stage.width(),
        stage.top() + layer.position[1] * stage.height(),
    );
    let size = Vec2::new(
        layer.scale[0].abs() * stage.width(),
        layer.scale[1].abs() * stage.height(),
    );
    let (sin, cos) = layer.rotation.to_radians().sin_cos();
    let bounds = Vec2::new(
        size.x * cos.abs() + size.y * sin.abs(),
        size.x * sin.abs() + size.y * cos.abs(),
    );
    Rect::from_center_size(center, bounds)
}

fn layer_has_renderable_content(
    layer: &Layer,
    playhead_sec: f32,
    camera_view: bool,
    previews: &std::collections::HashMap<String, (egui::TextureHandle, [u32; 2])>,
) -> bool {
    if !layer.visible
        || crate::audio::is_audio(layer)
        || playhead_sec < layer.start_sec
        || playhead_sec >= layer.end_sec
        || (!camera_view && layer.kind == LayerKind::Camera)
    {
        return false;
    }
    if layer.is_group {
        return match layer.group_mode {
            crate::state::GroupMode::Normal => layer.children.iter().any(|child| {
                layer_has_renderable_content(child, playhead_sec, camera_view, previews)
            }),
            crate::state::GroupMode::Mask => {
                layer
                    .children
                    .split_first()
                    .is_some_and(|(stencil, contents)| {
                        layer_has_renderable_content(stencil, playhead_sec, camera_view, previews)
                            && contents.iter().any(|child| {
                                layer_has_renderable_content(
                                    child,
                                    playhead_sec,
                                    camera_view,
                                    previews,
                                )
                            })
                    })
            }
            crate::state::GroupMode::Exclude => layer.children.iter().skip(1).any(|child| {
                layer_has_renderable_content(child, playhead_sec, camera_view, previews)
            }),
        };
    }
    if layer.opacity <= 0.0 {
        return false;
    }
    match layer.kind {
        LayerKind::Shape => {
            let fill_visible = match layer.fill_mode {
                FillMode::None => false,
                FillMode::Solid => layer.color[3] > 0,
                FillMode::Gradient => layer.gradient_stops.iter().any(|stop| stop.color[3] > 0),
                FillMode::Media => previews.contains_key(&fill_preview_key(&layer.id)),
            };
            fill_visible
                || (layer.stroke_enabled && layer.stroke_color[3] > 0)
                || (layer.border_added && layer.border_enabled && layer.border_color[3] > 0)
                || (layer.shadow_enabled && layer.shadow_alpha > 0.0)
        }
        LayerKind::Text => layer.fill_mode != FillMode::None && layer.color[3] > 0,
        LayerKind::Drawing => layer.strokes.iter().any(|stroke| stroke.color[3] > 0),
        LayerKind::Media => previews.contains_key(&layer.id),
        LayerKind::Camera => layer.color[3] > 0,
        LayerKind::Null => false,
        LayerKind::Group => false,
    }
}

#[cfg(test)]
fn hit_test_layers(
    layers: &[Layer],
    stage: Rect,
    point: Pos2,
    playhead_sec: f32,
    camera_view: bool,
) -> Option<String> {
    for layer in layers {
        if !layer.visible
            || crate::audio::is_audio(layer)
            || playhead_sec < layer.start_sec
            || playhead_sec >= layer.end_sec
            || (!camera_view && layer.kind == LayerKind::Camera)
        {
            continue;
        }
        if layer.is_group {
            match layer.group_mode {
                crate::state::GroupMode::Normal => {
                    if let Some(id) =
                        hit_test_layers(&layer.children, stage, point, playhead_sec, camera_view)
                    {
                        return Some(id);
                    }
                }
                crate::state::GroupMode::Mask | crate::state::GroupMode::Exclude => {
                    let Some(stencil) = layer.children.first() else {
                        continue;
                    };
                    let inside_stencil = layer_contains_point(
                        stencil,
                        stage,
                        point,
                        &Default::default(),
                        playhead_sec,
                        camera_view,
                    );
                    let allowed = if layer.group_mode == crate::state::GroupMode::Mask {
                        inside_stencil
                    } else {
                        !inside_stencil
                    };
                    if allowed {
                        for child in layer.children.iter().skip(1) {
                            if layer_contains_point(
                                child,
                                stage,
                                point,
                                &Default::default(),
                                playhead_sec,
                                camera_view,
                            ) {
                                if let Some(id) = hit_test_layers(
                                    std::slice::from_ref(child),
                                    stage,
                                    point,
                                    playhead_sec,
                                    camera_view,
                                ) {
                                    return Some(id);
                                }
                            }
                        }
                    }
                }
            }
            continue;
        }
        if layer_contains_point(
            layer,
            stage,
            point,
            &Default::default(),
            playhead_sec,
            camera_view,
        ) {
            return Some(layer.id.clone());
        }
    }
    None
}

fn layer_contains_point(
    layer: &Layer,
    stage: Rect,
    point: Pos2,
    rig: &crate::rig::Frame,
    playhead_sec: f32,
    camera_view: bool,
) -> bool {
    if !layer.visible
        || crate::audio::is_audio(layer)
        || playhead_sec < layer.start_sec
        || playhead_sec >= layer.end_sec
        || (!camera_view && layer.kind == LayerKind::Camera)
    {
        return false;
    }
    if !layer.is_group {
        let has_visible_content = layer.opacity > 0.0
            && match layer.kind {
                LayerKind::Shape => {
                    (match layer.fill_mode {
                        FillMode::None => false,
                        FillMode::Solid => layer.color[3] > 0,
                        FillMode::Gradient => {
                            layer.gradient_stops.iter().any(|stop| stop.color[3] > 0)
                        }
                        FillMode::Media => layer.fill_media_source.is_some(),
                    }) || (layer.stroke_enabled && layer.stroke_color[3] > 0)
                        || (layer.border_added && layer.border_enabled && layer.border_color[3] > 0)
                        || (layer.shadow_enabled && layer.shadow_alpha > 0.0)
                }
                LayerKind::Text => layer.fill_mode != FillMode::None && layer.color[3] > 0,
                LayerKind::Drawing => layer.strokes.iter().any(|stroke| stroke.color[3] > 0),
                LayerKind::Media | LayerKind::Camera => layer.color[3] > 0,
                LayerKind::Null => false,
                LayerKind::Group => false,
            };
        if let Some(v) = &layer.vector {
            let uv = unbounded_uv(stage, layer, rig.unmap(&layer.id, stage, point));
            let local = (Vec2::from(uv) - Vec2::splat(0.5)).to_pos2();
            return has_visible_content
                && v.outlines(Vec2::splat(1.))
                    .iter()
                    .filter(|c| c.len() >= 3 && point_in_polygon(local, c))
                    .count()
                    % 2
                    == 1;
        }
        return has_visible_content
            && point_in_polygon(
                rig.unmap(&layer.id, stage, point),
                &layer_polygon(stage, layer),
            );
    }
    match layer.group_mode {
        crate::state::GroupMode::Normal => layer
            .children
            .iter()
            .any(|child| layer_contains_point(child, stage, point, rig, playhead_sec, camera_view)),
        crate::state::GroupMode::Mask => {
            layer
                .children
                .split_first()
                .is_some_and(|(stencil, contents)| {
                    layer_contains_point(stencil, stage, point, rig, playhead_sec, camera_view)
                        && contents.iter().any(|child| {
                            layer_contains_point(
                                child,
                                stage,
                                point,
                                rig,
                                playhead_sec,
                                camera_view,
                            )
                        })
                })
        }
        crate::state::GroupMode::Exclude => {
            layer
                .children
                .split_first()
                .is_some_and(|(stencil, contents)| {
                    !layer_contains_point(stencil, stage, point, rig, playhead_sec, camera_view)
                        && contents.iter().any(|child| {
                            layer_contains_point(
                                child,
                                stage,
                                point,
                                rig,
                                playhead_sec,
                                camera_view,
                            )
                        })
                })
        }
    }
}

fn point_in_polygon(point: Pos2, polygon: &[Pos2]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let mut inside = false;
    for (start, end) in polygon
        .iter()
        .zip(polygon.iter().cycle().skip(1))
        .take(polygon.len())
    {
        let crosses = (start.y > point.y) != (end.y > point.y)
            && point.x < (end.x - start.x) * (point.y - start.y) / (end.y - start.y) + start.x;
        if crosses {
            inside = !inside;
        }
    }
    inside
}

fn viewport_drag(
    stage: Rect,
    layer: &Layer,
    pointer: Pos2,
    kind: ViewportGestureKind,
) -> ViewportDrag {
    let center = layer_bounds(stage, layer).center();
    let pointer_angle_start = (pointer.y - center.y)
        .atan2(pointer.x - center.x)
        .to_degrees();
    ViewportDrag {
        layer_id: layer.id.clone(),
        kind,
        pointer_start: [pointer.x, pointer.y],
        position_start: layer.position,
        scale_start: layer.scale,
        rotation_start: layer.rotation,
        pointer_angle_start,
    }
}

fn begin_viewport_drag(
    state: &mut EditorState,
    stage: Rect,
    pointer: Pos2,
    kind: ViewportGestureKind,
) {
    let px = stage.width() / state.project.width.max(1) as f32;
    if let Some(drag) = state.selected().map(|l| {
        let pointer = if matches!(kind, ViewportGestureKind::Rotate) {
            pointer - l.anchor_offset(px)
        } else {
            pointer
        };
        viewport_drag(stage, l, pointer, kind)
    }) {
        state.record_history();
        state.viewport_drag = Some(drag);
    }
}

fn update_viewport_drag(
    state: &mut EditorState,
    stage: Rect,
    pointer: Pos2,
    shift: bool,
) -> [Option<f32>; 2] {
    let mut guides = [None, None];
    let Some(drag) = state.viewport_drag.clone() else {
        return guides;
    };
    let delta = Vec2::new(
        pointer.x - drag.pointer_start[0],
        pointer.y - drag.pointer_start[1],
    );
    if state.selected_layer.as_deref() != Some(drag.layer_id.as_str()) {
        return guides;
    }
    let mut position = drag.position_start;
    if matches!(drag.kind, ViewportGestureKind::Move) {
        position = [
            (position[0] + delta.x / stage.width().max(1.0)).clamp(-1.0, 2.0),
            (position[1] + delta.y / stage.height().max(1.0)).clamp(-1.0, 2.0),
        ];
        let mut nearest = [7.0, 7.0];
        for target in state
            .active_layers()
            .iter()
            .filter(|layer| {
                layer.id != drag.layer_id
                    && !layer.is_group
                    && layer.visible
                    && !crate::audio::is_audio(layer)
                    && state.playhead_sec >= layer.start_sec
                    && state.playhead_sec < layer.end_sec
            })
            .map(|layer| layer.position)
            .chain(std::iter::once([0.5, 0.5]))
        {
            for axis in 0..2 {
                let distance = (position[axis] - target[axis]).abs() * stage.size()[axis];
                if distance <= nearest[axis] {
                    nearest[axis] = distance;
                    guides[axis] = Some(target[axis]);
                }
            }
        }
        for axis in 0..2 {
            position[axis] = guides[axis].unwrap_or(position[axis]);
        }
    }
    let px = stage.width() / state.project.width.max(1) as f32;
    let time = state.playhead_sec;
    let tolerance = 0.5 / state.fps();
    if let Some(layer) = state.selected_mut() {
        let old_pose = layer.pose();
        match drag.kind {
            ViewportGestureKind::Move => {
                layer.position = position;
            }
            ViewportGestureKind::Resize {
                x_direction,
                y_direction,
            } => {
                let (sin, cos) = drag.rotation_start.to_radians().sin_cos();
                let dx = delta.x * cos + delta.y * sin;
                let dy = delta.y * cos - delta.x * sin;
                if y_direction == 0 {
                    // Text box width changes independently of the type size. Keep the left edge fixed.
                    let width = stage.width().max(1.);
                    layer.scale[0] = (drag.scale_start[0] + dx / width).clamp(0.02, 4.);
                    let offset = (layer.scale[0] - drag.scale_start[0]) * width * 0.5;
                    layer.position = [
                        drag.position_start[0] + cos * offset / width,
                        drag.position_start[1] + sin * offset / stage.height().max(1.),
                    ];
                } else if layer.aspect_lock && !shift {
                    let center = stage.min
                        + Vec2::new(
                            stage.width() * drag.position_start[0],
                            stage.height() * drag.position_start[1],
                        );
                    let start = Pos2::new(drag.pointer_start[0], drag.pointer_start[1]);
                    let factor = (pointer.distance(center) / start.distance(center).max(1.0))
                        .clamp(0.2, 3.0);
                    layer.scale = drag.scale_start.map(|v| (v * factor).clamp(0.02, 4.0));
                } else {
                    layer.scale = [
                        (drag.scale_start[0] + dx * f32::from(x_direction) * 2.0 / stage.width())
                            .clamp(0.02, 4.0),
                        (drag.scale_start[1] + dy * f32::from(y_direction) * 2.0 / stage.height())
                            .clamp(0.02, 4.0),
                    ];
                }
            }
            ViewportGestureKind::Rotate => {
                let center = Pos2::new(
                    stage.left() + drag.position_start[0] * stage.width(),
                    stage.top() + drag.position_start[1] * stage.height(),
                ) + layer.anchor_offset(px);
                let angle = (pointer.y - center.y)
                    .atan2(pointer.x - center.x)
                    .to_degrees();
                let mut rotation = drag.rotation_start + angle - drag.pointer_angle_start;
                if shift {
                    rotation = (rotation / 15.0).round() * 15.0;
                }
                layer.rotation = rotation.rem_euclid(360.0);
            }
        }
        // Auto-keyframe: record transform changes at playhead.
        {
            let channels: &[crate::animation::Channel] = match drag.kind {
                ViewportGestureKind::Move => &[crate::animation::Channel::X, crate::animation::Channel::Y],
                ViewportGestureKind::Resize { .. } => &[crate::animation::Channel::Scale, crate::animation::Channel::X, crate::animation::Channel::Y],
                ViewportGestureKind::Rotate => &[crate::animation::Channel::Rotation],
            };
            let has_any = !layer.transform_keyframes.is_empty();
            for &ch in channels {
                let exists = layer.transform_keyframes.iter().any(|k| (k.time_sec - time).abs() < tolerance && (k.channel == ch || k.channel == crate::animation::Channel::All));
                // If no keyframes exist yet, create the first one at playhead so the move is recorded.
                // If keyframes exist, auto-add/update at playhead for this channel.
                if !exists && (has_any || time > tolerance) {
                    layer.transform_keyframes.push(crate::state::TransformKeyframe {
                        time_sec: time,
                        channel: ch,
                        curve: None,
                        shape: layer.shape.clone(),
                        position: layer.position,
                        z: layer.z,
                        scale: layer.scale,
                        rotation: layer.rotation,
                        rotation_x: layer.rotation_x,
                        rotation_y: layer.rotation_y,
                        skew_x: layer.skew_x,
                        skew_y: layer.skew_y,
                        aspect_lock: layer.aspect_lock,
                    });
                }
            }
            if !layer.transform_keyframes.is_empty() {
                layer.transform_keyframes.sort_by(|l,r| l.time_sec.total_cmp(&r.time_sec));
            }
        }
        layer.update_pose_keys(time, tolerance);
        layer.transform_contents(old_pose, stage.width().max(1.) / stage.height().max(1.));
        state.dirty = true;
    }
    guides
}

fn draw_selection_controls(
    ui: &mut egui::Ui,
    state: &mut EditorState,
    stage: Rect,
    hidden: bool,
    snap_guides: [Option<f32>; 2],
    rig: &crate::rig::Frame,
) {
    let Some(layer) = state.selected().filter(|layer| {
        !hidden
            && (!layer.is_group || !layer.children.is_empty())
            && (!state.camera_view || layer.kind != LayerKind::Camera)
            && layer.visible
            && !crate::audio::is_audio(layer)
            && state.playhead_sec >= layer.start_sec
            && state.playhead_sec < layer.end_sec
    }) else {
        return;
    };
    let palette = theme::palette();
    if layer.kind == LayerKind::Camera {
        let painter = ui.painter_at(stage);
        let center = stage.lerp_inside(layer.position);
        let half = stage.size() * (0.5 / crate::rig::lens_scale(state, layer));
        let corners = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .map(|(x, y)| world_point(center, Pos2::new(x * half.x, y * half.y), layer.rotation));
        let line = Stroke::new(1., palette.ink.gamma_multiply(0.7));
        painter.line_segment([corners[0], corners[2]], line);
        painter.line_segment([corners[1], corners[3]], line);
        painter.add(Shape::closed_line(
            corners.to_vec(),
            Stroke::new(2., Color32::WHITE),
        ));
        return;
    }
    let bounds = layer_bounds(stage, layer);
    let center = bounds.center();
    let size = Vec2::new(
        layer.scale[0].abs() * stage.width(),
        layer.scale[1].abs() * stage.height(),
    );
    let local = |x: f32, y: f32| {
        skew_point(
            layer,
            center,
            world_point(center, Pos2::new(x * size.x, y * size.y), layer.rotation),
        )
    };
    let corners = [
        local(-0.5, -0.5),
        local(0.5, -0.5),
        local(0.5, 0.5),
        local(-0.5, 0.5),
    ]
    .map(|p| rig.map(layer, stage, p));
    let raw_center = center;
    let center = rig.map(layer, stage, center);
    let top = corners[0].lerp(corners[1], 0.5);
    let drawing = layer.kind == LayerKind::Drawing;
    let rotation_handle = top + (top - center).normalized() * 25.0;
    let id = layer.id.clone();
    let painter = ui.painter_at(stage);
    let text_handle =
        crate::mobile::stacked(ui.ctx().content_rect().size()) && crate::text_tool::editing(state);
    if text_handle || layer.kind == LayerKind::Null {
        let point = if text_handle {
            let point = corners[1].lerp(corners[2], 0.5);
            painter.add(Shape::closed_line(
                corners.to_vec(),
                Stroke::new(1., palette.ink.gamma_multiply(0.28)),
            ));
            painter.circle_filled(point, 10., palette.mint);
            point
        } else {
            painter.circle_stroke(center, 9., Stroke::new(1.5, palette.mint));
            for v in [Vec2::X, Vec2::Y] {
                painter.line_segment(
                    [center - v * 14., center + v * 14.],
                    Stroke::new(1.4, palette.mint),
                );
            }
            center
        };
        let handle = ui.interact(
            Rect::from_center_size(point, Vec2::splat(32.)),
            ui.make_persistent_id(("layer-handle", &id)),
            Sense::drag(),
        );
        if handle.drag_started() {
            if let Some(pointer) = ui.input(|i| i.pointer.press_origin()) {
                begin_viewport_drag(
                    state,
                    stage,
                    rig.unmap(&id, stage, pointer),
                    if text_handle {
                        ViewportGestureKind::Resize {
                            x_direction: 1,
                            y_direction: 0,
                        }
                    } else {
                        ViewportGestureKind::Move
                    },
                );
            }
        }
        if handle.dragged() {
            if let Some(pointer) = handle.interact_pointer_pos() {
                update_viewport_drag(state, stage, rig.unmap(&id, stage, pointer), false);
            }
        }
        if handle.drag_stopped() {
            state.viewport_drag = None;
        }
        return;
    }
    if !layer.is_group
        && layer.kind != LayerKind::Camera
        && state.tab == crate::state::InspectorTab::Transform
        && state.transform_subtab == crate::state::TransformSubTab::Rotation
    {
        let px = stage.width() / rig.width.max(1.);
        let pivot = rig.map(layer, stage, raw_center + layer.anchor_offset(px));
        let response = ui
            .interact(
                Rect::from_center_size(pivot, Vec2::splat(26.)),
                ui.make_persistent_id(("pivot", &id)),
                Sense::drag(),
            )
            .on_hover_text("Drag pivot");
        painter.circle_filled(pivot, 6., palette.panel);
        painter.circle_stroke(pivot, 6., Stroke::new(1.5, palette.mint));
        painter.circle_filled(pivot, 2., palette.mint);
        if response.drag_started() {
            state.record_history();
        }
        if response.dragged() {
            if let (Some(pointer), Some(layer)) =
                (response.interact_pointer_pos(), state.selected_mut())
            {
                let pos = rig.unmap(&id, stage, pointer);
                layer.set_anchor_offset((pos - raw_center) / px);
                state.dirty = true;
            }
        }
    }
    if let Some(target) = snap_guides[0] {
        let x = stage.left() + target * stage.width();
        painter.line_segment(
            [Pos2::new(x, stage.top()), Pos2::new(x, stage.bottom())],
            Stroke::new(1.0, palette.mint),
        );
    }
    if let Some(target) = snap_guides[1] {
        let y = stage.top() + target * stage.height();
        painter.line_segment(
            [Pos2::new(stage.left(), y), Pos2::new(stage.right(), y)],
            Stroke::new(1.0, palette.mint),
        );
    }
    if (crate::mobile::stacked(ui.ctx().content_rect().size())
        && state.tab != crate::state::InspectorTab::Transform)
        || matches!(
            state.tab,
            crate::state::InspectorTab::Effects | crate::state::InspectorTab::Camera
        )
    {
        if !drawing
            && !matches!(
                state.tab,
                crate::state::InspectorTab::Camera | crate::state::InspectorTab::Blending
            )
        {
            painter.add(Shape::closed_line(
                corners.to_vec(),
                Stroke::new(1., Color32::WHITE),
            ));
        }
        return;
    }
    painter.add(Shape::closed_line(
        corners.to_vec(),
        Stroke::new(1.5, palette.mint),
    ));
    let handles = [
        (corners[0], -1, -1, "nw"),
        (corners[1], 1, -1, "ne"),
        (corners[2], 1, 1, "se"),
        (corners[3], -1, 1, "sw"),
    ];
    for (position, x_direction, y_direction, salt) in handles {
        let rect = Rect::from_center_size(position, Vec2::splat(13.0));
        let response = ui.interact(
            rect,
            ui.make_persistent_id(("viewport-resize", &id, salt)),
            Sense::click_and_drag(),
        );
        painter.circle_filled(position, 5.0, palette.panel);
        painter.circle_stroke(position, 5.0, Stroke::new(1.8, palette.mint));
        if response.drag_started() {
            if let Some(pointer) = ui
                .input(|i| i.pointer.press_origin())
                .or(response.interact_pointer_pos())
            {
                begin_viewport_drag(
                    state,
                    stage,
                    rig.unmap(&id, stage, pointer),
                    ViewportGestureKind::Resize {
                        x_direction,
                        y_direction,
                    },
                );
            }
        }
        if response.dragged() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let shift = ui.ctx().input(|input| input.modifiers.shift);
                let _ = update_viewport_drag(state, stage, rig.unmap(&id, stage, pointer), shift);
            }
        }
        if response.drag_stopped() {
            state.viewport_drag = None;
        }
    }
    painter.line_segment([top, rotation_handle], Stroke::new(1.0, palette.mint));
    let rotation_rect = Rect::from_center_size(rotation_handle, Vec2::splat(15.0));
    let rotation_response = ui.interact(
        rotation_rect,
        ui.make_persistent_id(("viewport-rotate", &id)),
        Sense::click_and_drag(),
    );
    painter.circle_filled(rotation_handle, 6.0, palette.mint);
    painter.circle_stroke(rotation_handle, 6.0, Stroke::new(1.5, palette.panel));
    if rotation_response.drag_started() {
        if let Some(pointer) = ui
            .input(|i| i.pointer.press_origin())
            .or(rotation_response.interact_pointer_pos())
        {
            begin_viewport_drag(
                state,
                stage,
                rig.unmap(&id, stage, pointer),
                ViewportGestureKind::Rotate,
            );
        }
    }
    if rotation_response.dragged() {
        if let Some(pointer) = rotation_response.interact_pointer_pos() {
            let shift = ui.ctx().input(|input| input.modifiers.shift);
            let _ = update_viewport_drag(state, stage, rig.unmap(&id, stage, pointer), shift);
        }
    }
    if rotation_response.drag_stopped() {
        state.viewport_drag = None;
    }
}

fn draw_workspace_grid(painter: &egui::Painter, area: Rect) {
    let mut x = area.left();
    while x <= area.right() {
        painter.line_segment(
            [Pos2::new(x, area.top()), Pos2::new(x, area.bottom())],
            Stroke::new(1.0, theme::palette().text.gamma_multiply(0.035)),
        );
        x += 28.0;
    }
    let mut y = area.top();
    while y <= area.bottom() {
        painter.line_segment(
            [Pos2::new(area.left(), y), Pos2::new(area.right(), y)],
            Stroke::new(1.0, theme::palette().text.gamma_multiply(0.035)),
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
            Stroke::new(1.0, theme::palette().text.gamma_multiply(0.145)),
        );
        x += step;
    }
    let mut y = stage.top();
    while y <= stage.bottom() {
        painter.line_segment(
            [Pos2::new(stage.left(), y), Pos2::new(stage.right(), y)],
            Stroke::new(1.0, theme::palette().text.gamma_multiply(0.145)),
        );
        y += step;
    }
}

fn draw_layer(
    painter: &egui::Painter,
    stage: Rect,
    layer: &Layer,
    previews: &std::collections::HashMap<String, (egui::TextureHandle, [u32; 2])>,
    fill_color: Color32,
) {
    let center = Pos2::new(
        stage.left() + layer.position[0] * stage.width(),
        stage.top() + layer.position[1] * stage.height(),
    );
    let size = Vec2::new(
        (layer.scale[0].abs() * stage.width()).max(1.0),
        (layer.scale[1].abs() * stage.height()).max(1.0),
    );
    if layer.fill_mode == FillMode::None
        && !layer.stroke_enabled
        && !layer.shadow_enabled
        && !(layer.border_added && layer.border_enabled)
    {
        return;
    }
    let color = blended_color(fill_color, theme::palette().canvas, layer.blend_mode);
    let stroke = layer.stroke_enabled.then(|| {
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
    if let Some(v) = &layer.vector {
        let paths = v.outlines(size);
        let media = previews.get(&fill_preview_key(&layer.id));
        let mut mesh = egui::Mesh::default();
        if let Some((tex, _)) = media.filter(|_| layer.fill_mode == FillMode::Media) {
            mesh.texture_id = tex.id();
        }
        let project = |pt| world_point(center, pt, layer.rotation);
        crate::shapes::strips(paths.iter().map(Vec::as_slice), |quad| {
            let i = mesh.vertices.len() as u32;
            for pt in quad {
                let uv = pt.to_vec2() / size + Vec2::splat(0.5);
                let pos = project(pt);
                match layer.fill_mode {
                    FillMode::Solid => mesh.colored_vertex(pos, color),
                    FillMode::Gradient => {
                        let c = gradient_color_at(
                            &layer.gradient_stops,
                            layer.gradient_type,
                            layer.gradient_angle,
                            uv.x,
                            uv.y,
                            layer.opacity,
                        );
                        mesh.colored_vertex(
                            pos,
                            blended_color(c, theme::palette().canvas, layer.blend_mode),
                        );
                    }
                    FillMode::Media => {
                        let Some((_, dims)) = media else {
                            return;
                        };
                        let uv = match layer.fill_media_fit {
                            FillMediaFit::Cover => cover_uv(size, dims).lerp_inside(uv),
                            FillMediaFit::Contain => ((uv - Vec2::splat(0.5)) * size
                                / fit_image_size(size, dims).max(Vec2::splat(1.))
                                + Vec2::splat(0.5))
                            .to_pos2(),
                            FillMediaFit::Stretch => uv.to_pos2(),
                        };
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos,
                            uv,
                            color: Color32::from_white_alpha((layer.opacity * 255.) as u8),
                        });
                    }
                    FillMode::None => return,
                }
            }
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
        });
        if layer.shadow_enabled && !mesh.indices.is_empty() {
            let mut shadow = mesh.clone();
            shadow.texture_id = egui::TextureId::default();
            let [r, g, b, a] = layer.shadow_color;
            for v in &mut shadow.vertices {
                v.pos.y += 6.;
                v.uv = egui::epaint::WHITE_UV;
                v.color = Color32::from_rgba_unmultiplied(
                    r,
                    g,
                    b,
                    (a as f32 * layer.opacity * layer.shadow_alpha) as u8,
                );
            }
            if layer.shadow_size > 0. {
                shadow = crate::export::blur_mesh(
                    painter.ctx(),
                    shadow,
                    layer.shadow_size.min(40.),
                    &format!("shadow-{}", layer.id),
                );
            }
            painter.add(Shape::mesh(shadow));
        }
        if !mesh.indices.is_empty() {
            painter.add(Shape::mesh(mesh));
        }
        for path in paths.into_iter().filter(|c| c.len() > 1) {
            let points: Vec<_> = path.into_iter().map(project).collect();
            if let Some(stroke) = stroke {
                draw_trimmed_stroke(painter, layer, &points, stroke);
            }
            if layer.border_added && layer.border_enabled {
                let [r, g, b, a] = layer.border_color;
                painter.add(Shape::closed_line(
                    points,
                    Stroke::new(
                        layer.border_width,
                        Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * layer.opacity) as u8),
                    ),
                ));
            }
        }
        return;
    }
    let custom_stroke = layer.stroke_start > 0.0
        || layer.stroke_end < 100.0
        || layer.stroke_join != crate::state::StrokeJoin::Miter;
    let outline = stroke.filter(|_| !custom_stroke);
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
            if let Some(stroke) = stroke.filter(|_| custom_stroke) {
                let path = shape_local_points(size, &layer.shape)
                    .into_iter()
                    .map(|p| world_point(center, p, layer.rotation))
                    .collect::<Vec<_>>();
                draw_trimmed_stroke(painter, layer, &path, stroke);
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
            crate::text_tool::paint(painter, layer, center, size, color);
        }
        LayerKind::Drawing => {
            draw_strokes(painter, stage, layer);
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
        LayerKind::Null => {}
        LayerKind::Group => {}
        LayerKind::Media => {
            if let Some((texture, dimensions)) = previews.get(&layer.id) {
                let view = &layer.media_display;
                let mut uv = if view.fit == FillMediaFit::Cover {
                    cover_uv(size, dimensions)
                } else {
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.))
                };
                if view.flip_x {
                    std::mem::swap(&mut uv.min.x, &mut uv.max.x);
                }
                if view.flip_y {
                    std::mem::swap(&mut uv.min.y, &mut uv.max.y);
                }
                draw_textured_shape(
                    painter,
                    center,
                    if view.fit == FillMediaFit::Contain {
                        fit_image_size(size, dimensions)
                    } else {
                        size
                    },
                    layer.rotation,
                    "Rectangle",
                    MediaStyle {
                        texture_id: texture.id(),
                        uv,
                        opacity: layer.opacity,
                    },
                );
            }
        }
    }
}

fn draw_trimmed_stroke(painter: &egui::Painter, layer: &Layer, points: &[Pos2], stroke: Stroke) {
    use crate::state::{StrokeCap, StrokeJoin};
    let edges = || {
        points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .take(points.len())
    };
    let length = edges().map(|(a, b)| a.distance(*b)).sum::<f32>();
    let start = length * layer.stroke_start.clamp(0.0, 100.0) / 100.0;
    let end = length * layer.stroke_end.clamp(0.0, 100.0) / 100.0;
    if start >= end || length <= 0.0 {
        return;
    }
    let mut offset = 0.0;
    let mut path = Vec::with_capacity(points.len() + 1);
    for (&a, &b) in edges() {
        let len = a.distance(b);
        if len > 0.0 && offset + len > start && offset < end {
            if path.is_empty() {
                path.push(a.lerp(b, ((start - offset) / len).clamp(0.0, 1.0)));
            }
            path.push(a.lerp(b, ((end - offset) / len).clamp(0.0, 1.0)));
        }
        offset += len;
    }
    if path.len() < 2 {
        return;
    }
    let last = path.len() - 1;
    let radius = stroke.width / 2.0;
    if layer.stroke_join == StrokeJoin::Round {
        for &p in &path[1..last] {
            painter.circle_filled(p, radius, stroke.color);
        }
    }
    if start == 0.0 && end == length {
        path.pop();
        painter.add(Shape::closed_line(path, stroke));
        return;
    }
    match layer.stroke_cap {
        StrokeCap::Round => {
            for &p in &[path[0], path[last]] {
                painter.circle_filled(p, radius, stroke.color);
            }
        }
        StrokeCap::Square => {
            let first = (path[0] - path[1]).normalized();
            let tail = (path[last] - path[last - 1]).normalized();
            path[0] += first * radius;
            path[last] += tail * radius;
        }
        StrokeCap::Butt => {}
    }
    painter.add(Shape::line(path, stroke));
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
    if let Some(local) = crate::shapes::contour(shape, size) {
        let points: Vec<_> = local
            .into_iter()
            .map(|pt| world_point(center, pt, rotation))
            .collect();
        if !style.outline_only {
            crate::shapes::paint(painter, &points, style.color);
        }
        if outline.width > 0. {
            painter.add(Shape::closed_line(points, outline));
        }
        return;
    }
    let points = match shape {
        "Circle" if (size.x - size.y).abs() < 0.01 => {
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
        "Circle" => shape_local_points(size, shape)
            .into_iter()
            .map(|pt| center + pt.to_vec2())
            .collect(),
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

pub(crate) fn shape_local_points(size: Vec2, shape: &str) -> Vec<Pos2> {
    if let Some(points) = crate::shapes::contour(shape, size) {
        return points;
    }
    let half = size * 0.5;
    match shape {
        "Circle" => (0..64)
            .map(|index| {
                let angle =
                    -std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::TAU / 64.0;
                Pos2::new(angle.cos() * half.x, angle.sin() * half.y)
            })
            .collect(),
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
    let background = theme::palette().canvas;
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

pub(crate) fn blended_color(color: Color32, background: Color32, mode: BlendMode) -> Color32 {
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

fn stroke_rgba(layer: &Layer, stroke: &LayerStroke) -> [u8; 4] {
    if layer.color_keyframes.is_empty() {
        stroke.color
    } else {
        layer.color
    }
}

fn draw_strokes(painter: &egui::Painter, stage: Rect, layer: &Layer) {
    for stroke in &layer.strokes {
        let rgba = stroke_rgba(layer, stroke);
        let opacity = layer.opacity;
        let color = Color32::from_rgba_unmultiplied(
            rgba[0],
            rgba[1],
            rgba[2],
            (f32::from(rgba[3]) * opacity.clamp(0.0, 1.0)).round() as u8,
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
    let mut pieces = Vec::new();
    for stroke in std::mem::take(&mut layer.strokes) {
        let hit =
            |p: &[f32; 2]| (p[0] - point[0]).hypot(p[1] - point[1]) <= radius + stroke.size * 0.5;
        if !stroke.points.iter().any(hit) {
            pieces.push(stroke);
            continue;
        }
        for part in stroke.points.split(hit).filter(|p| !p.is_empty()) {
            pieces.push(LayerStroke {
                points: part.to_vec(),
                color: stroke.color,
                size: stroke.size,
            });
        }
    }
    layer.strokes = pieces;
}

// SVG snapshots exercise layer geometry and styling in rendering tests.
#[cfg(test)]
pub fn export_svg(state: &EditorState) -> Result<String, String> {
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        state.project.width, state.project.height, state.project.width, state.project.height
    );
    let rig = crate::rig::Frame::new(state);
    export_svg_layers(&mut svg, state, &rig, &state.layers, 1.)?;
    svg.push_str("</svg>");
    Ok(svg)
}

#[cfg(test)]
fn export_svg_layers(
    svg: &mut String,
    state: &EditorState,
    rig: &crate::rig::Frame,
    layers: &[Layer],
    parent_opacity: f32,
) -> Result<(), String> {
    use crate::state::GroupMode;
    use std::fmt::Write;
    let width = state.project.width as f32;
    let height = state.project.height as f32;
    for layer in layers.iter().rev() {
        if !layer.visible
            || crate::audio::is_audio(layer)
            || state.playhead_sec < layer.start_sec
            || state.playhead_sec >= layer.end_sec
            || layer.kind == LayerKind::Null
            || layer.kind == LayerKind::Camera
        {
            continue;
        }
        let alpha = parent_opacity * layer.opacity.clamp(0., 1.);
        if alpha <= 0. {
            continue;
        }
        if layer.is_group {
            // Children already use composition coordinates. Only the stencil
            // and inherited opacity need applying at the container boundary.
            if layer.group_mode == GroupMode::Normal {
                export_svg_layers(svg, state, rig, &layer.children, alpha)?;
                continue;
            }
            let Some((stencil, contents)) = layer.children.split_first() else {
                continue;
            };
            let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height));
            let regions = mask_regions(
                stencil,
                stage,
                state.playhead_sec,
                false,
                &state.image_previews,
                rig,
            );
            let exclude = layer.group_mode == GroupMode::Exclude;
            if regions.is_empty() {
                if exclude {
                    export_svg_layers(svg, state, rig, contents, alpha)?;
                }
                continue;
            }
            let coverage = if stencil.is_group {
                stencil.opacity.clamp(0., 1.)
            } else {
                layer_fill_alpha_at(stage, stencil, layer_bounds(stage, stencil).center())
            };
            // The monotonically growing output position gives nested masks
            // unique XML-safe ids independent of imported layer names.
            let id = svg.len();
            write!(svg, r#"<defs><mask id="mask{id}" maskUnits="userSpaceOnUse" x="0" y="0" width="{width}" height="{height}">"#).unwrap();
            let color = if exclude {
                write!(
                    svg,
                    r#"<rect width="{width}" height="{height}" fill="white"/>"#
                )
                .unwrap();
                "black"
            } else {
                "white"
            };
            write!(
                svg,
                r#"<path fill="{color}" fill-opacity="{coverage:.4}" d=""#
            )
            .unwrap();
            for polygon in regions {
                for (i, point) in polygon.iter().enumerate() {
                    let cmd = if i == 0 { 'M' } else { 'L' };
                    write!(svg, "{cmd}{:.3} {:.3}", point.x, point.y).unwrap();
                }
                svg.push('Z');
            }
            write!(svg, r#""/></mask></defs><g mask="url(#mask{id})">"#).unwrap();
            export_svg_layers(svg, state, rig, contents, alpha)?;
            svg.push_str("</g>");
            continue;
        }
        if rig.active(&layer.id) {
            let [a, b, c, d, e, f] = rig.get(&layer.id).approx_affine().0;
            write!(svg, r#"<g transform="matrix({a} {b} {c} {d} {e} {f})">"#).unwrap();
        }
        let x = layer.position[0] * width;
        let y = layer.position[1] * height;
        let layer_width = layer.scale[0].abs() * width;
        let layer_height = layer.scale[1].abs() * height;
        let [r, g, b, a] = fx::fill(layer, fx::frame(state, layer));
        let color = format!("#{r:02X}{g:02X}{b:02X}");
        let opacity = f32::from(a) / 255.0 * alpha;
        let skewed = layer.skew_x != 0. || layer.skew_y != 0.;
        if skewed {
            let [kx, ky] =
                [layer.skew_x, layer.skew_y].map(|v| v.clamp(-75., 75.).to_radians().tan());
            write!(
                svg,
                r#"<g transform="matrix(1 {ky} {kx} 1 {} {})">"#,
                -kx * y,
                -ky * x
            )
            .unwrap();
        }
        match layer.kind {
            LayerKind::Shape => {
                write!(
                    svg,
                    r#"<g transform="translate({x:.3} {y:.3}) rotate({:.3})" fill="{color}" fill-opacity="{opacity:.4}">"#,
                    layer.rotation
                )
                .expect("writing to a String cannot fail");
                let frame = fx::frame(state, layer);
                let size = Vec2::new(layer_width, layer_height);
                if let Some(e) = fx::active(layer, "particles") {
                    for dot in fx::particles(e, frame, state.playhead_sec - layer.start_sec) {
                        let pos = dot.uv * size;
                        write!(
                            svg,
                            r#"<circle cx="{}" cy="{}" r="{}" fill="white" fill-opacity="{}"/>"#,
                            pos.x,
                            pos.y,
                            dot.radius * size.min_elem(),
                            alpha * f32::from(dot.color.a()) / 255.
                        )
                        .unwrap();
                    }
                } else if let Some(v) = &layer.vector {
                    svg.push_str(r#"<path fill-rule="evenodd" "#);
                    if layer.fill_mode == FillMode::None {
                        svg.push_str(r#"fill="none" "#);
                    }
                    if layer.stroke_enabled {
                        let [r, g, b, a] = layer.stroke_color;
                        write!(svg,r##"stroke="#{r:02X}{g:02X}{b:02X}" stroke-width="{}" stroke-opacity="{}" "##,layer.stroke_width,a as f32/255.*alpha).unwrap();
                    }
                    svg.push_str("d=\"");
                    for c in v.outlines(size).into_iter().filter(|c| c.len() > 1) {
                        for (i, pt) in c.iter().enumerate() {
                            let cmd = if i == 0 { 'M' } else { 'L' };
                            write!(svg, "{cmd}{:.3} {:.3}", pt.x, pt.y).unwrap();
                        }
                        svg.push('Z');
                    }
                    svg.push_str("\"/>");
                } else if let Some(points) = displaced_outline(layer, size, frame)
                    .or_else(|| crate::shapes::contour(&layer.shape, size))
                {
                    svg.push_str("<polygon points=\"");
                    for pt in points {
                        write!(svg, "{:.3},{:.3} ", pt.x, pt.y).unwrap();
                    }
                    svg.push_str("\"/>");
                } else {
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
                }
                svg.push_str("</g>");
            }
            LayerKind::Text => {
                let (family, weight) = layer.text_style.face.svg();
                let style = if layer.text_style.italic {
                    "italic"
                } else {
                    "normal"
                };
                let (anchor, offset) = layer.text_style.alignment.anchor();
                let left = x + offset * layer_width;
                let size = (layer_height * 0.36).clamp(3., 512.);
                let spacing = 1.2 * size;
                let start_y = y - layer.text.matches('\n').count() as f32 * spacing * 0.5;
                write!(svg,r#"<text x="{left:.3}" y="{start_y:.3}" fill="{color}" fill-opacity="{opacity:.4}" text-anchor="{anchor}" font-family="{family}" font-weight="{weight}" font-style="{style}" dominant-baseline="central" font-size="{size:.3}" transform="rotate({:.3} {x:.3} {y:.3})">"#,layer.rotation).unwrap();
                for (i, line) in layer.text.split('\n').enumerate() {
                    if i == 0 {
                        svg.push_str(&escape_xml(line));
                    } else {
                        let y = start_y + i as f32 * spacing;
                        write!(
                            svg,
                            r#"<tspan x="{left:.3}" y="{y:.3}">{}</tspan>"#,
                            escape_xml(line)
                        )
                        .unwrap();
                    }
                }
                svg.push_str("</text>");
            }
            LayerKind::Drawing => {
                for stroke in &layer.strokes {
                    if stroke.points.is_empty() {
                        continue;
                    }
                    let rgba = stroke_rgba(layer, stroke);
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
                        rgba[0],
                        rgba[1],
                        rgba[2],
                        f32::from(rgba[3]) / 255.0 * alpha,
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
            LayerKind::Null => {}
            LayerKind::Media => {
                let source = layer
                    .source
                    .as_deref()
                    .ok_or_else(|| format!("Media layer '{}' has no source path", layer.name))?;
                let href = if source.starts_with("data:") {
                    let Some((mime, payload)) = source.split_once(";base64,") else {
                        return Err(format!("Invalid embedded media in '{}'", layer.name));
                    };
                    if !matches!(
                        mime,
                        "data:image/png" | "data:image/jpeg" | "data:image/webp" | "data:image/bmp"
                    ) || payload.is_empty()
                        || !payload
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
                    {
                        return Err(format!("Unsupported embedded media in '{}'", layer.name));
                    }
                    std::borrow::Cow::Borrowed(source)
                } else {
                    let path = std::path::Path::new(source)
                        .canonicalize()
                        .map_err(|error| {
                            format!("Could not resolve media '{}': {error}", layer.name)
                        })?;
                    std::borrow::Cow::Owned(escape_xml(&format!(
                        "file://{}",
                        escape_uri(&path.to_string_lossy())
                    )))
                };
                write!(
                    svg,
                    r#"<image x="{:.3}" y="{:.3}" width="{layer_width:.3}" height="{layer_height:.3}" opacity="{alpha:.4}" transform="rotate({:.3} {x:.3} {y:.3})" preserveAspectRatio="xMidYMid meet" xlink:href="{href}"/>"#,
                    x - layer_width * 0.5,
                    y - layer_height * 0.5,
                    layer.rotation,
                )
                .expect("writing to a String cannot fail");
            }
            LayerKind::Group => {}
        }
        if skewed {
            svg.push_str("</g>");
        }
        if rig.active(&layer.id) {
            svg.push_str("</g>");
        }
    }
    Ok(())
}

#[cfg(test)]
fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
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
    use crate::state::LayerKind;
    use exoalight_shared::project::{FrameRate, Project};

    fn editor_state_with_layer() -> EditorState {
        let mut project = Project::new(
            "viewport-test",
            "Viewport Test",
            1920,
            1080,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        project.duration_frames = 480;
        let mut state = EditorState::new(project, None);
        state.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::WHITE);
        state
    }

    fn polygon_area(points: &[Pos2]) -> f32 {
        points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .take(points.len())
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum::<f32>()
            .abs()
            * 0.5
    }

    #[test]
    fn shape_mask_intersection_and_exclusion_split_polygons_correctly() {
        let subject = [
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 0.0),
            Pos2::new(10.0, 10.0),
            Pos2::new(0.0, 10.0),
        ];
        let stencil = [
            Pos2::new(2.0, 2.0),
            Pos2::new(8.0, 2.0),
            Pos2::new(8.0, 8.0),
            Pos2::new(2.0, 8.0),
        ];

        let intersection = intersect_convex_polygons(&subject, &stencil);
        assert!((polygon_area(&intersection) - 36.0).abs() < 0.01);
        let remainder = subtract_convex_polygon(&subject, &stencil);
        assert!((remainder.iter().map(|part| polygon_area(part)).sum::<f32>() - 64.0).abs() < 0.01);
    }

    #[test]
    fn eyedropper_samples_the_visible_pattern_in_a_group() {
        let mut state = editor_state_with_layer();
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(960., 540.));
        let layer = &mut state.layers[0];
        layer.fill_mode = FillMode::Media;
        layer.fill_media_fit = FillMediaFit::Stretch;
        layer.fill_media_source = Some("builtin:Sunset Wave".into());
        layer.skew_x = 10.;
        let image = crate::inspector::decode_fill_source("builtin:Sunset Wave").unwrap();
        let px = image.to_rgba8();
        let [r, g, b, a] = px.get_pixel(px.width() / 2, px.height() / 2).0;
        let mut group = layer.clone();
        group.is_group = true;
        group.children.push(layer.clone());
        assert_eq!(
            sample_pixel(&group, stage, stage.center(), &Default::default(), 0., true),
            Some(Color32::from_rgba_unmultiplied(r, g, b, a))
        );
        assert!(sample_pixel(&group, stage, Pos2::ZERO, &Default::default(), 0., true).is_none());
    }

    #[test]
    fn camera_zoom_distance_and_fov_share_the_scene_transform() {
        let mut state = editor_state_with_layer();
        state.add_layer(LayerKind::Camera, "Camera", "Camera", Color32::WHITE);
        let zoom = |s: &EditorState| crate::rig::lens_scale(s, &s.layers[0]);
        assert_eq!(zoom(&state), 1.);
        state.camera_distance = 467.5;
        assert_eq!(zoom(&state), 2.);
        state.fov = 120.;
        assert!((zoom(&state) - 2. / 3.).abs() < 0.001);
        state.zoom_pct = 300;
        assert!((zoom(&state) - 2. / 3.).abs() < 0.001);
        state.zoom_pct = 40;
        assert!((zoom(&state) - 2. / 3.).abs() < 0.001);
    }

    #[test]
    fn active_camera_projects_and_unprojects_only_visible_frames() {
        let mut s = editor_state_with_layer();
        s.add_layer(LayerKind::Camera, "Camera", "Camera", Color32::WHITE);
        s.layers[0].position = [0.25, 0.5];
        s.layers[0].rotation = 90.;
        s.camera_distance = 467.5;
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1080.));
        let point = Pos2::new(500., 540.);
        let projected =
            |s: &EditorState| crate::rig::Frame::preview(s).map(&s.layers[1], stage, point);
        assert_eq!(projected(&s), point);
        s.camera_view = true;
        let view = projected(&s);
        assert!(view.distance(Pos2::new(960., 500.)) < 0.01);
        assert!(
            crate::rig::Frame::preview(&s)
                .unmap(&s.layers[1].id, stage, view)
                .distance(point)
                < 0.01
        );
        s.layers[0].visible = false;
        assert_eq!(projected(&s), point);
        s.layers[0].visible = true;
        s.playhead_sec = s.layers[0].end_sec;
        assert_eq!(projected(&s), point);
    }

    #[test]
    fn viewport_move_resize_and_rotation_update_layer_transform() {
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0));
        let mut state = editor_state_with_layer();
        let layer = state.selected().unwrap().clone();
        state.viewport_drag = Some(viewport_drag(
            stage,
            &layer,
            Pos2::new(100.0, 100.0),
            ViewportGestureKind::Move,
        ));
        assert_eq!(
            update_viewport_drag(&mut state, stage, Pos2::new(150.0, 100.0), false),
            [None, Some(0.5)]
        );
        assert!((state.selected().unwrap().position[0] - 0.55).abs() < 0.001);

        let layer = state.selected().unwrap().clone();
        state.viewport_drag = Some(viewport_drag(
            stage,
            &layer,
            Pos2::new(600.0, 400.0),
            ViewportGestureKind::Resize {
                x_direction: 1,
                y_direction: 1,
            },
        ));
        let original_scale = layer.scale;
        update_viewport_drag(&mut state, stage, Pos2::new(650.0, 450.0), false);
        assert!(state.selected().unwrap().scale[0] > original_scale[0]);
        assert!(state.selected().unwrap().scale[1] > original_scale[1]);
        let resized = state.selected().unwrap();
        assert_eq!(
            (resized.start_sec, resized.end_sec),
            (layer.start_sec, layer.end_sec)
        );

        let layer = state.selected().unwrap().clone();
        let center = Pos2::new(
            layer.position[0] * stage.width(),
            layer.position[1] * stage.height(),
        );
        let from = center + Vec2::new(100.0, 0.0);
        let to = center + Vec2::new(0.0, 100.0);
        state.viewport_drag = Some(viewport_drag(
            stage,
            &layer,
            from,
            ViewportGestureKind::Rotate,
        ));
        update_viewport_drag(&mut state, stage, to, false);
        assert!((state.selected().unwrap().rotation - 90.0).abs() < 0.01);
        assert!(!state.undo_stack.is_empty());
    }

    #[test]
    fn viewport_snap_guides_follow_the_actual_center_target() {
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0));
        let mut state = editor_state_with_layer();
        let moving_id = state.selected_layer.clone().unwrap();
        state.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::WHITE);
        let sibling_id = state.selected_layer.clone().unwrap();
        state
            .active_layers_mut()
            .iter_mut()
            .find(|layer| layer.id == moving_id)
            .unwrap()
            .position = [0.5, 0.5];
        state
            .active_layers_mut()
            .iter_mut()
            .find(|layer| layer.id == sibling_id)
            .unwrap()
            .position = [0.8, 0.3];
        state.select_layer(Some(moving_id.clone()));
        let layer = state.selected().unwrap().clone();
        state.viewport_drag = Some(viewport_drag(
            stage,
            &layer,
            Pos2::new(500.0, 300.0),
            ViewportGestureKind::Move,
        ));

        let guides = update_viewport_drag(&mut state, stage, Pos2::new(794.0, 300.0), false);

        assert_eq!(guides, [Some(0.8), Some(0.5)]);
        assert_eq!(state.selected().unwrap().position, [0.8, 0.5]);
    }

    #[test]
    fn ellipse_uses_both_axes_for_hit_testing_and_rotation() {
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.));
        let mut layer = Layer::new(
            "Wing".into(),
            LayerKind::Shape,
            "Circle",
            Color32::WHITE,
            0.,
            10.,
        );
        layer.scale = [0.1, 0.5];
        let long = stage.center() + Vec2::Y * 80.;
        let short = stage.center() + Vec2::X * 80.;
        let outline = layer_polygon(stage, &layer);
        assert!(point_in_polygon(long, &outline));
        assert!(!point_in_polygon(short, &outline));
        layer.rotation = 90.;
        let rotated = layer_polygon(stage, &layer);
        assert!(point_in_polygon(short, &rotated));
        assert!(!point_in_polygon(long, &rotated));
    }

    #[test]
    fn masked_groups_only_hit_test_visible_content() {
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0));
        let mut stencil = Layer::new(
            "Stencil".to_owned(),
            LayerKind::Shape,
            "Rectangle",
            Color32::WHITE,
            0.0,
            10.0,
        );
        stencil.position = [0.55, 0.5];
        stencil.scale = [0.5, 0.5];
        let mut content = Layer::new(
            "Content".to_owned(),
            LayerKind::Shape,
            "Rectangle",
            Color32::WHITE,
            0.0,
            10.0,
        );
        content.position = [0.75, 0.5];
        content.scale = [0.4, 0.4];
        let content_id = content.id.clone();
        let mut group = Layer::new(
            "Mask".to_owned(),
            LayerKind::Group,
            "Rectangle",
            Color32::TRANSPARENT,
            0.0,
            10.0,
        );
        group.is_group = true;
        group.group_mode = crate::state::GroupMode::Mask;
        group.children = vec![stencil.clone(), content.clone()];
        let layers = vec![group];
        let inside = Pos2::new(stage.left() + 0.7 * stage.width(), stage.center().y);
        let outside = Pos2::new(stage.left() + 0.9 * stage.width(), stage.center().y);

        assert_eq!(
            hit_test_layers(&layers, stage, inside, 1.0, false),
            Some(content_id.clone())
        );
        assert_eq!(hit_test_layers(&layers, stage, outside, 1.0, false), None);

        let mut excluded = layers[0].clone();
        excluded.group_mode = crate::state::GroupMode::Exclude;
        assert_eq!(
            hit_test_layers(std::slice::from_ref(&excluded), stage, inside, 1.0, false),
            None
        );
        let outside_stencil_content =
            Pos2::new(stage.left() + 0.85 * stage.width(), stage.center().y);
        assert_eq!(
            hit_test_layers(
                std::slice::from_ref(&excluded),
                stage,
                outside_stencil_content,
                1.0,
                false
            ),
            Some(content_id.clone())
        );

        let mut hidden_stencil = layers[0].clone();
        hidden_stencil.children[0].visible = false;
        assert_eq!(
            hit_test_layers(
                std::slice::from_ref(&hidden_stencil),
                stage,
                inside,
                1.0,
                false
            ),
            None
        );
        hidden_stencil.group_mode = crate::state::GroupMode::Exclude;
        assert_eq!(
            hit_test_layers(
                std::slice::from_ref(&hidden_stencil),
                stage,
                inside,
                1.0,
                false
            ),
            Some(content_id)
        );
    }

    #[test]
    fn viewport_hit_testing_prioritizes_the_topmost_timeline_layer() {
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0));
        let mut hexagon = Layer::new(
            "Hexagon 1".to_owned(),
            LayerKind::Shape,
            "Hexagon",
            Color32::from_rgb(0, 200, 150),
            0.0,
            10.0,
        );
        hexagon.position = [0.5, 0.5];
        hexagon.scale = [0.7, 0.7];
        let hexagon_id = hexagon.id.clone();
        let mut square = Layer::new(
            "Square 1".to_owned(),
            LayerKind::Shape,
            "Rectangle",
            Color32::from_rgb(76, 109, 156),
            0.0,
            10.0,
        );
        square.position = [0.5, 0.5];
        square.scale = [0.7, 0.7];
        let mut circle = Layer::new(
            "Circle 1".to_owned(),
            LayerKind::Shape,
            "Circle",
            Color32::from_rgb(180, 100, 100),
            0.0,
            10.0,
        );
        circle.position = [0.5, 0.5];
        circle.scale = [0.7, 0.7];

        assert_eq!(
            hit_test_layers(
                &[hexagon, square, circle],
                stage,
                stage.center(),
                1.0,
                false
            ),
            Some(hexagon_id)
        );
    }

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
        let mut project = exoalight_shared::project::Project::new(
            "svg-test",
            "Blank",
            1920,
            1080,
            exoalight_shared::project::FrameRate {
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
    fn svg_nested_groups_clip_embedded_images_and_respect_visibility() {
        use crate::state::GroupMode;
        use base64::Engine;
        let mut state = editor_state_with_layer();
        let mut png = std::io::Cursor::new(Vec::new());
        let image = image::RgbaImage::from_pixel(4, 4, image::Rgba([220, 70, 50, 255]));
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let source = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png.into_inner())
        );
        let mut media = state.layers.pop().unwrap();
        media.kind = LayerKind::Media;
        media.source = Some(source.clone().into());
        media.scale = [1., 1.];
        media.rotation = 20.;
        let mut stencil = Layer::new(
            "Stencil".into(),
            LayerKind::Shape,
            "Circle",
            Color32::WHITE,
            0.,
            10.,
        );
        stencil.scale = [0.2, 0.4];
        let mut mask = Layer::new(
            "Mask".into(),
            LayerKind::Group,
            "",
            Color32::TRANSPARENT,
            0.,
            10.,
        );
        mask.group_mode = GroupMode::Mask;
        mask.children = vec![stencil, media];
        let mut group = Layer::new(
            "Group".into(),
            LayerKind::Group,
            "",
            Color32::TRANSPARENT,
            0.,
            10.,
        );
        group.opacity = 0.5;
        group.children.push(mask);
        state.layers.push(group);
        let svg = export_svg(&state).unwrap();
        assert_eq!(svg.matches("<image ").count(), 1);
        assert!(!svg.contains("<ellipse"));
        assert!(svg.contains(&source));
        assert!(svg.contains(r#"opacity="0.5000" transform="rotate(20.000"#));
        assert!(svg.contains(r#"<path fill="white""#));
        assert!(svg.contains(r#"mask="url(#mask"#));
        state.layers[0].children[0].group_mode = GroupMode::Exclude;
        let excluded = export_svg(&state).unwrap();
        assert!(excluded.contains(r#"<path fill="black""#));
        state.layers[0].children[0].children[0].visible = false;
        let no_stencil = export_svg(&state).unwrap();
        assert!(no_stencil.contains("<image ") && !no_stencil.contains("<mask "));
        state.layers[0].children[0].group_mode = GroupMode::Mask;
        assert!(!export_svg(&state).unwrap().contains("<image "));
        state.seek(11.);
        assert!(!export_svg(&state).unwrap().contains("<image "));
    }

    #[test]
    fn added_shapes_export_to_their_own_geometry() {
        let project = exoalight_shared::project::Project::new(
            "shape-test",
            "Shapes",
            1920,
            1080,
            exoalight_shared::project::FrameRate {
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
