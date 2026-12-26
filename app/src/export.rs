//! Software output of the editor's composition meshes, without selection UI.
use crate::{app, inspector, rig, state::EditorState, theme, viewport};
use eframe::egui::{self, epaint::ImageData, ColorImage, Pos2, Rect, TextureId, Vec2};
pub(crate) use exoalight_raster::raster;
use exoalight_shared::project::Project;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Project,
    Png,
    Mp4,
    Gif,
    Sequence,
}
pub(crate) fn preview_png(project: Project) -> Result<Vec<u8>, String> {
    let mb = crate::state::motion_blur_samples_from_metadata(&project.metadata);
    let mut renderer = Renderer::new(project)?;
    renderer.state.seek(renderer.state.playhead_sec);
    let mut image = image::RgbaImage::new(renderer.state.project.width, renderer.state.project.height);
    renderer.render_motion_blur(&mut image, mb, 0.5)?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}

struct Renderer {
    ctx: egui::Context,
    state: EditorState,
    textures: exoalight_raster::Textures,
    videos: crate::media::Videos,
}

impl Renderer {
    fn new(project: Project) -> Result<Self, String> {
        if project.width == 0
            || project.height == 0
            || u64::from(project.width) * u64::from(project.height) > 67_108_864
        {
            return Err("Invalid export dimensions".into());
        }
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut state = EditorState::new(project, None);
        app::load_project_images(&ctx, &mut state, 8192);
        inspector::load_fill_previews(&ctx, &mut state);
        let mut all = Vec::new();
        crate::state::collect_layers(&state.layers, &mut all);
        if let Some(layer) = all.into_iter().find(|l| {
            l.kind == crate::state::LayerKind::Media
                && l.source.is_some()
                && !state.image_previews.contains_key(&l.id)
        }) {
            return Err(format!("Missing image for {}", layer.name));
        }
        Ok(Self {
            ctx,
            state,
            textures: Default::default(),
            videos: Default::default(),
        })
    }

    #[cfg(test)]
    fn render(&mut self) -> Result<image::RgbaImage, String> {
        let mut image = image::RgbaImage::new(self.state.project.width, self.state.project.height);
        self.render_into(&mut image)?;
        Ok(image)
    }

    fn render_motion_blur(
        &mut self,
        image: &mut image::RgbaImage,
        samples: u8,
        shutter: f32,
    ) -> Result<(), String> {
        let samples = usize::from(samples.clamp(1, crate::state::MAX_MOTION_BLUR_SAMPLES));
        if samples == 1 {
            return self.render_into(image);
        }
        let base = self.state.playhead_sec;
        let dt = shutter.clamp(0., 1.) / self.state.fps().max(1.);
        let result = (|| {
            // Accumulate premultiplied RGBA so averaging moving edges does not
            // darken them toward transparent black.
            let mut acc = vec![[0u64; 4]; image.as_raw().len() / 4];
            for i in 0..samples {
                let t = base - dt * 0.5 + dt * (i as f32 + 0.5) / samples as f32;
                self.state.seek(t.max(0.0));
                self.render_into(image)?;
                for (sum, pixel) in acc.iter_mut().zip(image.pixels()) {
                    let alpha = u64::from(pixel[3]);
                    for c in 0..3 {
                        sum[c] += u64::from(pixel[c]) * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let n = samples as u64;
            for (dst, sum) in image.as_mut().chunks_exact_mut(4).zip(acc.iter()) {
                let alpha = (sum[3] + n / 2) / n;
                dst[3] = alpha.min(255) as u8;
                for c in 0..3 {
                    dst[c] = if sum[3] == 0 {
                        0
                    } else {
                        ((sum[c] * 255 + sum[3] / 2) / sum[3]).min(255) as u8
                    };
                }
            }
            Ok(())
        })();
        // Restore the requested frame even if a sample failed, so a failed
        // export never leaves the editor or a retry at a subframe time.
        self.state.seek(base);
        result
    }

    fn render_into(&mut self, image: &mut image::RgbaImage) -> Result<(), String> {
        self.videos.render(&self.ctx, &mut self.state)?;
        let state = &self.state;
        let (w, h) = (state.project.width, state.project.height);
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32, h as f32));
        let mut out = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(stage),
                ..Default::default()
            },
            |ui| {
                let rig = rig::Frame::new(state);
                viewport::draw_layer_tree(
                    &ui.painter_at(stage),
                    stage,
                    &state.layers,
                    state.playhead_sec,
                    false,
                    &state.image_previews,
                    &rig,
                    1.0,
                );
            },
        );
        for (id, updates) in &out.textures_delta.set {
            for delta in updates {
                let ImageData::Color(src) = &delta.image;
                if let Some([x, y]) = delta.pos {
                    let dst = Arc::make_mut(self.textures.get_mut(id).ok_or("Missing texture")?);
                    for row in 0..src.height() {
                        let a = (row + y) * dst.width() + x;
                        dst.pixels_mut()[a..a + src.width()].copy_from_slice(
                            &src.pixels()[row * src.width()..(row + 1) * src.width()],
                        );
                    }
                } else {
                    self.textures.insert(*id, src.clone());
                }
            }
        }
        let meshes = self
            .ctx
            .tessellate(std::mem::take(&mut out.shapes), out.pixels_per_point);
        let bg = crate::state::background(&state.project).unwrap_or([0; 4]);
        exoalight_raster::compose(image, bg, &meshes, &self.textures)?;
        for id in &out.textures_delta.free {
            self.textures.remove(id);
        }
        out.drop_without_applying_deltas();
        Ok(())
    }
}

#[cfg(any(target_os = "android", test))]
mod phone;
pub mod native {
    use super::*;
    use std::path::Path;
    pub(crate) fn write_frames(
        project: Project,
        format: Format,
        path: &Path,
        mut progress: impl FnMut(f32) -> Result<(), String>,
    ) -> Result<(), String> {
        progress(0.)?;
        let mb = crate::state::motion_blur_samples_from_metadata(&project.metadata);
        let mut renderer = Renderer::new(project)?;
        if format == Format::Png {
            let mut image = image::RgbaImage::new(renderer.state.project.width, renderer.state.project.height);
            renderer.render_motion_blur(&mut image, mb, 0.5)?;
            return image.save_with_format(path, image::ImageFormat::Png).map_err(|e| e.to_string());
        }
        if format == Format::Sequence {
            std::fs::create_dir(path)
                .map_err(|e| format!("Cannot create a new sequence directory: {e}"))?;
            let p = &renderer.state.project;
            let count = p.duration_frames.max(1);
            let mut image = image::RgbaImage::new(p.width, p.height);
            for frame in 0..count {
                renderer.state.seek(frame as f32 / renderer.state.fps());
                renderer.render_motion_blur(&mut image, mb, 0.5)?;
                image
                    .save(path.join(format!("{frame:06}.png")))
                    .map_err(|e| e.to_string())?;
                progress((frame + 1) as f32 / count as f32)?;
            }
            return Ok(());
        }
        #[cfg(target_os = "android")]
        match format {
            Format::Mp4 => super::phone::mp4(&mut renderer, path, progress),
            Format::Gif => super::phone::gif(&mut renderer, path, progress),
            _ => Err("Unknown video format".into()),
        }
        #[cfg(not(target_os = "android"))]
        desktop(renderer, format, path, progress)
    }

    #[cfg(not(target_os = "android"))]
    fn desktop(
        mut renderer: Renderer,
        format: Format,
        path: &Path,
        mut progress: impl FnMut(f32) -> Result<(), String>,
    ) -> Result<(), String> {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let p = &renderer.state.project;
        let count = p.duration_frames.max(1);
        let rate = p.frame_rate;
        let size = format!("{}x{}", p.width, p.height);
        let _audio_input;
        let mut cmd = {
            let mut command = Command::new("ffmpeg");
            command.args([
                "-nostdin",
                "-v",
                "error",
                "-n",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgba",
                "-video_size",
                &size,
                "-framerate",
                &format!("{}/{}", rate.numerator, rate.denominator),
                "-i",
                "pipe:0",
            ]);
            if format == Format::Mp4 {
                _audio_input = crate::audio::render::input(&mut command, &renderer.state)?;
                command.args([
                    "-threads",
                    "2",
                    "-filter_threads",
                    "1",
                    "-crf",
                    "15",
                    "-preset",
                    "veryfast",
                    "-vf",
                    "pad=ceil(iw/2)*2:ceil(ih/2)*2:color=black",
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                    "-f",
                    "mp4",
                ]);
            } else {
                command.args([
                    "-an",
                    "-threads",
                    "1",
                    "-filter_threads",
                    "1",
                    "-loop",
                    "0",
                    "-f",
                    "gif",
                ]);
            }
            command
                .arg(path)
                .stdin(Stdio::piped())
                .spawn()
                .map_err(|e| format!("FFmpeg is required for video and GIF export. {e}"))?
        };
        let result = (|| {
            let mut image =
                image::RgbaImage::new(renderer.state.project.width, renderer.state.project.height);
            for frame in 0..count {
                renderer.state.seek(frame as f32 / renderer.state.fps());
                let mb = crate::state::motion_blur_samples_from_metadata(&renderer.state.project.metadata);
                renderer.render_motion_blur(&mut image, mb, 0.5)?;

                cmd.stdin
                    .as_mut()
                    .ok_or("No FFmpeg stream")?
                    .write_all(image.as_raw())
                    .map_err(|e| format!("FFmpeg stopped. Choose a new filename. {e}"))?;
                progress((frame + 1) as f32 / count as f32)?;
            }
            Ok::<(), String>(())
        })();
        {
            drop(cmd.stdin.take());
            if result.is_err() {
                let _ = cmd.kill();
                let _ = cmd.wait();
                return result;
            }
            if !cmd.wait().map_err(|e| e.to_string())?.success() {
                return Err(
                    "FFmpeg failed. Check the encoder and choose an unused filename.".into(),
                );
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inspector::add_catalog_effect, state::LayerKind};
    use egui::Color32;
    use exoalight_shared::project::{FrameRate, Interpolation, Keyframe};
    fn scene() -> EditorState {
        let mut p = Project::new(
            "render",
            "Test",
            96,
            96,
            FrameRate {
                numerator: 24,
                denominator: 1,
            },
        );
        p.duration_frames = 48;
        let mut state = EditorState::new(p, None);
        state.add_layer(
            LayerKind::Shape,
            "Box",
            "Rectangle",
            Color32::from_rgb(224, 68, 36),
        );
        state.layers[0].scale = [0.5, 0.5];
        state
    }
    #[test]
    fn layer_x_y_rotation_applies_in_render() {
        let mut s = scene();
        s.sync_project().unwrap();
        let base = Renderer::new(s.project.clone()).unwrap().render().unwrap();
        let mut r = Renderer::new(s.project.clone()).unwrap();
        r.state.layers[0].rotation_x = 45.;
        r.state.layers[0].rotation_y = 30.;
        let tilted = r.render().unwrap();
        assert_ne!(tilted, base, "X/Y rotation should change the rendered frame");
    }

    #[test]
    fn timing_export_and_seek_share_half_open_stacked_frames() {
        let mut s = scene();
        s.layers[0].color = [195, 175, 231, 255];
        let green = Color32::from_rgb(63, 181, 138);
        s.add_layer(LayerKind::Shape, "Top", "Rectangle", green);
        let id = s.layers[0].id.clone();
        s.seek_frame(3);
        s.trim_selected_to_playhead(true);
        s.seek_frame(8);
        s.trim_selected_to_playhead(false);
        s.sync_project().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let seq = dir.path().join("frames");
        native::write_frames(s.project.clone(), Format::Sequence, &seq, |_| Ok(())).unwrap();
        let mut r = Renderer::new(s.project).unwrap();
        let center = |img: &image::RgbaImage| img.get_pixel(48, 48).0;
        let mut player = crate::audio::Playback::default();
        r.state.seek_frame(0);
        r.state.playing = true;
        for f in 1..=9 {
            let next = player.advance(&r.state, 1. / 24.);
            r.state.seek(next);
            let png = image::open(seq.join(format!("{f:06}.png")))
                .unwrap()
                .to_rgba8();
            assert_eq!(r.render().unwrap(), png, "playback frame {f}");
        }
        for f in [0, 2, 3, 7, 8, 9, 7, 3, 2] {
            let expected = if (3..8).contains(&f) {
                green.to_array()
            } else {
                [195, 175, 231, 255]
            };
            let png = image::open(seq.join(format!("{f:06}.png")))
                .unwrap()
                .to_rgba8();
            assert_eq!(center(&png), expected, "export frame {f}");
            r.state.seek_frame(f);
            assert_eq!(center(&r.render().unwrap()), expected, "seek frame {f}");
        }
        r.state.seek_frame(6);
        r.state
            .begin_clip_drag(id, crate::state::timing::Edge::End, 0., 60.);
        r.state.adjust_clip(-2, false);
        assert_eq!(center(&r.render().unwrap()), [195, 175, 231, 255]);
        r.state.adjust_clip(0, false);
        assert_eq!(center(&r.render().unwrap()), green.to_array());
        r.state.finish_clip_drag(false);
        r.state.layers[0].visible = false;
        assert_eq!(center(&r.render().unwrap()), [195, 175, 231, 255]);
    }

    #[test]
    fn fx_catalog_render_smoke() {
        let mut s = scene();
        s.sync_project().unwrap();
        let mut renderer = Renderer::new(s.project).unwrap();
        renderer
            .state
            .select_layer(Some(renderer.state.layers[0].id.clone()));
        let source = renderer.render().unwrap();
        let keys: Vec<_> = renderer
            .state
            .effect_catalog
            .as_ref()
            .unwrap()
            .definitions
            .iter()
            .map(|d| d.key.clone())
            .collect();
        let mut changed = Vec::new();
        for key in &keys {
            renderer.state.layers[0].effects.clear();
            renderer.state.undo_stack.clear();
            assert!(add_catalog_effect(&mut renderer.state, key), "{key}");
            let output = renderer.render().unwrap();
            assert_eq!(output.dimensions(), source.dimensions(), "{key}");
            if output != source {
                changed.push(key.as_str());
            }
            renderer.state.layers[0].effects[0].enabled = false;
            assert_eq!(renderer.render().unwrap(), source, "disabled {key}");
        }
        assert_eq!(keys.len(), 242);
        assert!(changed.contains(&"brightnesscontrast"));
        eprintln!(
            "{} effects, {} changed the test frame at defaults: {changed:?}",
            keys.len(),
            changed.len()
        );
    }

    #[test]
    fn fx_projection_lighting_and_disabled_state_round_trip_to_png() {
        let mut s = scene();
        s.sync_project().unwrap();
        let source = Renderer::new(s.project.clone()).unwrap().render().unwrap();
        for key in ["pyramid", "flip", "bumpmap", "brightnesscontrast"] {
            s.layers[0].effects.clear();
            assert!(add_catalog_effect(&mut s, key));
            s.sync_project().unwrap();
            let mut render = Renderer::new(s.project.clone()).unwrap();
            let a = render.render().unwrap();
            assert_ne!(a, source, "{key}");
            assert!(a.pixels().any(|p| p[3] > 128), "{key}");
            assert_eq!(a[(0, 0)][3], 0);
            if key == "pyramid" {
                render.state.layers[0].effects[0]
                    .parameters
                    .insert("orientY".into(), 45.into());
                assert_ne!(a, render.render().unwrap());
            }
            render.state.layers[0].effects[0].enabled = false;
            assert_eq!(source, render.render().unwrap());
        }
    }

    #[test]
    fn animated_color_fill_round_trips_to_png_and_svg_without_changing_source() {
        let mut state = scene();
        assert!(add_catalog_effect(&mut state, "invert"));
        state.layers[0].effects[0].keyframes.insert(
            "amount".into(),
            [0., 1.]
                .into_iter()
                .enumerate()
                .map(|(i, v)| Keyframe {
                    frame: i as u64 * 24,
                    value: v.into(),
                    interpolation: Interpolation::Linear,
                })
                .collect(),
        );
        state.sync_project().unwrap();
        let mut renderer = Renderer::new(
            serde_json::from_slice(&serde_json::to_vec(&state.project).unwrap()).unwrap(),
        )
        .unwrap();
        renderer.state.seek(1.);
        assert_eq!(
            renderer.render().unwrap().get_pixel(48, 48).0,
            [31, 187, 219, 255]
        );
        assert!(viewport::export_svg(&renderer.state)
            .unwrap()
            .contains("#1FBBDB"));
        assert_eq!(renderer.state.layers[0].color, [224, 68, 36, 255]);
        renderer.state.seek(0.);
        assert_eq!(
            renderer.render().unwrap().get_pixel(48, 48).0,
            [224, 68, 36, 255]
        );
    }

    #[test]
    fn camera_fog_and_focus_preserve_transparency_and_round_trip() {
        let mut s = scene();
        s.add_layer(LayerKind::Camera, "Camera", "Camera", Color32::WHITE);
        s.fog = true;
        s.record_history();
        s.fog_settings = crate::state::FogSettings {
            color: [20, 80, 240],
            near: 835.,
            far: 1035.,
        };
        s.undo();
        assert_eq!(s.fog_settings, crate::state::FogSettings::default());
        s.redo();
        s.sync_project().unwrap();
        let mut renderer = Renderer::new(s.project).unwrap();
        let frame = renderer.render().unwrap();
        assert_eq!(frame.get_pixel(48, 48).0, [122, 74, 138, 255]);
        assert_eq!(frame.get_pixel(2, 4)[3], 0);
        assert_eq!(frame.get_pixel(22, 48)[3], 0);
        renderer.state.focus_distance = 0.;
        let frame = renderer.render().unwrap();
        assert!((1..255).contains(&frame.get_pixel(22, 48)[3]));
        renderer.state.focus_blur = false;
        renderer.state.layers[1].z = 110.;
        assert_eq!(
            renderer.render().unwrap().get_pixel(48, 48).0,
            [20, 80, 240, 255]
        );
        renderer.state.layers[1].z = -110.;
        assert_eq!(
            renderer.render().unwrap().get_pixel(48, 48).0,
            [224, 68, 36, 255]
        );
    }

    #[test]
    fn vector_fill_holes_survive_project_and_raster_export() {
        let mut s = scene();
        s.layers.clear();
        crate::vector::start(&mut s);
        let v = s.layers[0].vector.as_mut().unwrap();
        v.contours = [0.1, 0.35]
            .map(|x| crate::vector::Contour {
                points: vec![[x, x], [1. - x, x], [1. - x, 1. - x], [x, 1. - x]],
                smooth: false,
            })
            .to_vec();
        s.sync_project().unwrap();
        let mut renderer = Renderer::new(s.project).unwrap();
        let img = renderer.render().unwrap();
        assert_eq!(img.get_pixel(24, 48)[3], 255);
        assert_eq!(img.get_pixel(48, 48)[3], 0);
        assert_eq!(img.get_pixel(2, 48)[3], 0);
        let svg = viewport::export_svg(&renderer.state).unwrap();
        assert!(svg.contains("ZM"));
    }

    #[test]
    fn box_blur_softens_edges_and_fade_changes_frame_alpha() {
        let mut state = scene();
        assert!(add_catalog_effect(&mut state, "boxblur"));
        state.layers[0].effects[0]
            .parameters
            .insert("strength".into(), 0.6.into());
        state.sync_project().unwrap();
        let mut renderer = Renderer::new(state.project.clone()).unwrap();
        let frame = renderer.render().unwrap();
        assert_eq!(frame.get_pixel(48, 48)[3], 255);
        assert!((1..255).contains(&frame.get_pixel(23, 48)[3]));
        assert_eq!(frame.get_pixel(5, 48)[3], 0);
        state.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut state, "fade"));
        state.layers[0].effects[0]
            .parameters
            .insert("fadeIn".into(), 0.5.into());
        state.sync_project().unwrap();
        let mut renderer = Renderer::new(state.project).unwrap();
        assert_eq!(renderer.render().unwrap().get_pixel(48, 48)[3], 0);
        renderer.state.seek(0.25);
        assert!((120..136).contains(&renderer.render().unwrap().get_pixel(48, 48)[3]));
    }

    #[test]
    fn png_frame_preserves_transparency_and_animated_scale() {
        let mut state = scene();
        assert!(add_catalog_effect(&mut state, "scaleassist"));
        let e = &mut state.layers[0].effects[0];
        e.parameters.insert("axis".into(), 0.into());
        e.keyframes.insert(
            "scale".into(),
            [1., 2.]
                .into_iter()
                .enumerate()
                .map(|(i, v)| Keyframe {
                    frame: 24 * i as u64,
                    value: v.into(),
                    interpolation: Interpolation::Linear,
                })
                .collect(),
        );
        state.sync_project().unwrap();
        let mut r = Renderer::new(state.project).unwrap();
        let image = r.render().unwrap();
        assert_eq!(image.get_pixel(48, 48).0, [224, 68, 36, 255]);
        assert_eq!(image.get_pixel(15, 48)[3], 0);
        r.state.seek(0.5);
        let image = r.render().unwrap();
        assert_eq!(image.get_pixel(15, 48)[3], 255);
        assert_eq!(image.get_pixel(9, 48)[3], 0);
        assert_eq!(r.state.layers[0].scale, [0.5, 0.5]);
        r.state.seek(1.);
        assert_eq!(r.render().unwrap().get_pixel(9, 48)[3], 255);
        assert_eq!(image.get_pixel(48, 9)[3], 0);
    }
    #[test]
    fn particle_and_displacement_frames_are_reproducible() {
        for key in ["particles", "turbulentdisplace"] {
            let mut state = scene();
            assert!(add_catalog_effect(&mut state, key));
            state.sync_project().unwrap();
            let mut r = Renderer::new(state.project).unwrap();
            let first = r.render().unwrap();
            assert!(first.pixels().any(|px| px[3] != 0));
            r.state.layers[0].effects[0]
                .parameters
                .insert("seed".into(), 19.into());
            let different = r.render().unwrap();
            assert!(first != different, "{key}");
            r.state.layers[0].effects[0]
                .parameters
                .insert("seed".into(), 0.into());
            assert!(first == r.render().unwrap(), "{key}");
        }
    }

    #[test]
    fn motion_blur_blends_subframes_without_dark_edges_and_restores_playhead() {
        use crate::animation::Channel;
        use crate::state::TransformKeyframe;
        let mut s = scene();
        s.layers[0].position = [0.5, 0.5];
        let shape = s.layers[0].shape.clone();
        let scale = s.layers[0].scale;
        let aspect_lock = s.layers[0].aspect_lock;
        for (time_sec, x) in [(0.5, 0.2), (0.6, 0.8)] {
            s.layers[0].transform_keyframes.push(TransformKeyframe {
                channel: Channel::X,
                curve: Some(crate::animation::Curve::Preset(
                    crate::state::BorderShadowEasing::Linear,
                )),
                time_sec,
                shape: shape.clone(),
                position: [x, 0.5],
                z: 0.,
                scale,
                rotation: 0.,
                rotation_x: 0.,
                rotation_y: 0.,
                skew_x: 0.,
                skew_y: 0.,
                aspect_lock,
            });
        }
        s.set_motion_blur_samples(6);
        s.sync_project().unwrap();
        let mut r = Renderer::new(s.project).unwrap();
        let mut single = image::RgbaImage::new(96, 96);
        r.state.seek(0.55);
        r.render_motion_blur(&mut single, 1, 0.5).unwrap();
        let mut blurred = image::RgbaImage::new(96, 96);
        r.state.seek(0.55);
        r.render_motion_blur(&mut blurred, 6, 0.5).unwrap();
        assert!((r.state.playhead_sec - 0.55).abs() < 0.0001);
        let coverage = |img: &image::RgbaImage| {
            img.pixels().filter(|pixel| pixel[3] > 0).count()
        };
        assert!(coverage(&blurred) > coverage(&single));
        assert_ne!(blurred, single);
        let faded: Vec<_> = blurred
            .pixels()
            .filter(|pixel| pixel[3] > 0 && pixel[3] < 255)
            .collect();
        assert!(!faded.is_empty());
        assert!(faded.iter().all(|pixel| pixel[0] > 150));

        // A failed sample must still restore the requested playhead.
        let mut empty = image::RgbaImage::new(0, 0);
        assert!(r.render_motion_blur(&mut empty, 4, 0.5).is_err());
        assert!((r.state.playhead_sec - 0.55).abs() < 0.0001);
    }
}

// Blur premultiplied pixels, including transparent padding. Rasterize just
// the layer's bounds and cap the working bitmap for large zooms and exports.
pub(crate) fn blur_mesh(
    ctx: &egui::Context,
    mesh: egui::Mesh,
    radius: f32,
    layer: &str,
) -> egui::Mesh {
    raster_effects(ctx, mesh, radius, layer, None)
}

pub(crate) fn raster_effects(
    ctx: &egui::Context,
    mesh: egui::Mesh,
    radius: f32,
    layer: &str,
    effects: Option<(&crate::state::Layer, f32)>,
) -> egui::Mesh {
    raster_effects_scaled(ctx, mesh, radius, layer, effects, 1.0)
}

/// Software raster effects can run at a lower preview scale during editing;
/// exports always use scale 1.0 for full output resolution.
pub(crate) fn raster_effects_scaled(
    ctx: &egui::Context,
    mut mesh: egui::Mesh,
    radius: f32,
    layer: &str,
    effects: Option<(&crate::state::Layer, f32)>,
    quality: f32,
) -> egui::Mesh {
    if mesh.vertices.is_empty() {
        return mesh;
    }
    let atlas = if let Some((source, _)) = effects {
        let Some(texture) = crate::pixel_effects::source(ctx, source, mesh.texture_id) else {
            return mesh;
        };
        texture
    } else if mesh.texture_id == TextureId::default() {
        std::sync::Arc::new(ctx.fonts(|fonts| fonts.image()))
    } else {
        return mesh;
    };
    let bounds = mesh.calc_bounds().expand(radius + 2.);
    let quality = quality.clamp(0.25, 1.0);
    let scale = (1536. / bounds.width().max(bounds.height())).min(ctx.pixels_per_point())
        * quality;
    if !bounds.is_finite() || !scale.is_finite() || scale <= 0. {
        return mesh;
    }
    let size = (bounds.size() * scale).ceil();
    let (w, h) = (size.x as u32, size.y as u32);
    let mut pixels = image::RgbaImage::new(w, h);
    for v in &mut mesh.vertices {
        v.pos = ((v.pos - bounds.min) * scale).to_pos2();
    }
    for t in mesh.indices.chunks_exact(3) {
        raster(
            &mut pixels,
            &atlas,
            Rect::from_min_size(Pos2::ZERO, size),
            [0, 1, 2].map(|i| mesh.vertices[t[i] as usize]),
        );
    }
    if let Some((l, frame)) = effects {
        crate::pixel_effects::process(&mut pixels, l, frame);
    }
    if radius >= 0.5 {
        let radius = (radius * scale).round().max(1.) as u32;
        let mut scratch = image::RgbaImage::new(h, w);
        box_pass(&pixels, &mut scratch, radius);
        box_pass(&scratch, &mut pixels, radius);
    }
    let image = ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixels.as_raw());
    let texture = ctx.load_texture("box-blur", image, egui::TextureOptions::LINEAR);
    let mut result = egui::Mesh::with_texture(texture.id());
    result.add_rect_with_uv(
        Rect::from_min_size(bounds.min, size / scale),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        egui::Color32::WHITE,
    );
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(("blur", layer)), texture));
    result
}

fn box_pass(src: &image::RgbaImage, dst: &mut image::RgbaImage, r: u32) {
    let width = 2 * r + 1;
    for y in 0..src.height() {
        let mut sum = [0u32; 4];
        for x in 0..src.width() + r {
            if x < src.width() {
                for (s, c) in sum.iter_mut().zip(src[(x, y)].0) {
                    *s += u32::from(c);
                }
            }
            if x >= width {
                for (s, c) in sum.iter_mut().zip(src[(x - width, y)].0) {
                    *s -= u32::from(c);
                }
            }
            if x >= r {
                dst[(y, x - r)] = image::Rgba(sum.map(|v| ((v + r) / width) as u8));
            }
        }
    }
}

#[cfg(test)]
mod bench;
