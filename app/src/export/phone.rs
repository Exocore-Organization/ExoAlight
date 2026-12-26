//! Android encoders consume one reusable composition buffer at a time.
use super::Renderer;
use std::{
    borrow::Cow,
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

pub(super) fn gif(
    renderer: &mut Renderer,
    path: &Path,
    mut progress: impl FnMut(f32) -> Result<(), String>,
) -> Result<(), String> {
    let p = &renderer.state.project;
    let count = p.duration_frames.max(1);
    let rate = p.frame_rate;
    let (w, h) = (p.width, p.height);
    if w.max(h) > u16::MAX.into() {
        return Err("GIF dimensions are too large".into());
    }
    let mut image = image::RgbaImage::new(w, h);
    let mut indices = vec![0; w as usize * h as usize];
    let mut palette = [0u8; 768];
    let reason = |e: gif::EncodingError| e.to_string();
    let file = File::create_new(path).map_err(|e| e.to_string())?;
    let mut writer =
        gif::Encoder::new(BufWriter::new(file), w as u16, h as u16, &[]).map_err(reason)?;
    writer.set_repeat(gif::Repeat::Infinite).map_err(reason)?;
    // Round cumulative times, not individual delays. GIF viewers often
    // interpret 0-1 centisecond delays as 100 ms, so cap at 50 fps.
    let ticks = |f: u64| {
        (f as f64 * 100. * f64::from(rate.denominator) / f64::from(rate.numerator)).round() as u64
    };
    let total = ticks(count).max(2);
    let frames = count.min(total / 2);
    let mut at = 0;
    for i in 0..frames {
        // At high rates, sample the source visible at the start of each 20 ms
        // interval. Fold any spare centisecond into the last frame.
        let (f, until) = if frames < count {
            let f = rate
                .millis_to_frames(at * 10)
                .ok_or("Invalid GIF frame rate")?;
            (f, if i + 1 == frames { total } else { at + 2 })
        } else {
            (i, ticks(i + 1))
        };
        renderer.state.seek(f as f32 / renderer.state.fps());
        let mb = crate::state::motion_blur_samples_from_metadata(&renderer.state.project.metadata);
        renderer.render_motion_blur(&mut image, mb, 0.5)?;
        // Per-frame centroids preserve flat design colors without training a
        // palette or retaining previous images. Bucket lookup is constant time.
        let mut colors = [[0u64; 4]; 256];
        for (pixel, index) in image.as_raw().chunks_exact(4).zip(&mut indices) {
            *index = (pixel[0] & 224) | ((pixel[1] >> 3) & 28) | (pixel[2] >> 6);
            let bin = &mut colors[*index as usize];
            for i in 0..3 {
                bin[i] += u64::from(pixel[i]);
            }
            bin[3] += 1;
        }
        for (rgb, bin) in palette.chunks_exact_mut(3).zip(colors) {
            for i in 0..3 {
                rgb[i] = (bin[i] / bin[3].max(1)) as u8
            }
        }
        let frame = gif::Frame {
            width: w as u16,
            height: h as u16,
            buffer: Cow::Borrowed(&indices),
            palette: Some(palette.to_vec()),
            delay: until.saturating_sub(at).clamp(2, u16::MAX as u64) as u16,
            ..Default::default()
        };
        writer.write_frame(&frame).map_err(reason)?;
        at = until;
        progress((i + 1) as f32 / frames as f32)?;
    }
    writer
        .into_inner()
        .map_err(reason)?
        .flush()
        .map_err(|e| e.to_string())
}

use exoalight_raster::video::yuv;

#[cfg(target_os = "android")]
pub(super) fn mp4(
    renderer: &mut Renderer,
    path: &Path,
    mut progress: impl FnMut(f32) -> Result<(), String>,
) -> Result<(), String> {
    let p = &renderer.state.project;
    let count = p.duration_frames.max(1);
    let rate = p.frame_rate;
    let (w, h) = (p.width, p.height);
    let width = (w + 1) & !1;
    let height = (h + 1) & !1;
    let audio = crate::audio::render::android_input(&renderer.state)?;
    progress(0.)?;
    let mut movie = crate::android::movie::Movie::writer(
        path,
        width,
        height,
        renderer.state.fps(),
        audio.as_ref(),
    )?;
    drop(audio);
    let mut image = image::RgbaImage::new(w, h);
    let mut bytes = vec![0; width as usize * height as usize * 3 / 2];
    let micros = |n: u64| {
        (n as f64 * 1_000_000. * f64::from(rate.denominator) / f64::from(rate.numerator)).round()
            as i64
    };
    for frame in 0..count {
        renderer.state.seek(frame as f32 / renderer.state.fps());
        let mb = crate::state::motion_blur_samples_from_metadata(&renderer.state.project.metadata);
        renderer.render_motion_blur(&mut image, mb, 0.5)?;
        yuv(&image, &mut bytes);
        movie.transfer(micros(frame), &mut bytes)?;
        progress((frame + 1) as f32 / count as f32)?;
    }
    movie.finish(micros(count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use exoalight_shared::project::{FrameRate, Project};
    #[test]
    fn yuv_pads_odd_size_and_preserves_chroma_order() {
        for (rgb, expect) in [
            ([255, 0, 0, 255], [82, 90, 240]),
            ([0, 0, 0, 255], [16, 128, 128]),
            ([255; 4], [235, 128, 128]),
        ] {
            let mut out = [0; 12];
            yuv(
                &image::RgbaImage::from_pixel(3, 1, image::Rgba(rgb)),
                &mut out,
            );
            assert_eq!(&out[..8], &[expect[0]; 8]);
            assert_eq!(&out[8..10], &[expect[1]; 2]);
            assert_eq!(&out[10..], &[expect[2]; 2]);
        }
    }
    #[test]
    fn fast_gif_samples_from_frame_zero_and_keeps_the_last_tick() {
        use crate::state::LayerKind;
        use eframe::egui::Color32;
        for (fps, second) in [(60, Color32::GREEN), (120, Color32::BLUE)] {
            let rate = FrameRate {
                numerator: fps,
                denominator: 1,
            };
            let mut p = Project::new("id", "gif", 64, 64, rate);
            p.duration_frames = u64::from(fps / 15); // 67 ms rounds to 7 ticks.
            let mut renderer = Renderer::new(p).unwrap();
            for (i, color) in [Color32::RED, Color32::GREEN, Color32::BLUE]
                .into_iter()
                .enumerate()
            {
                renderer
                    .state
                    .add_layer(LayerKind::Shape, "Box", "Rectangle", color);
                renderer.state.layers[0].start_sec = i as f32 / fps as f32;
            }
            let tmp = tempfile::tempdir().unwrap();
            let path = tmp.path().join("fast.gif");
            let mut progress = 0.;
            gif(&mut renderer, &path, |p| {
                progress = p;
                Ok(())
            })
            .unwrap();
            assert_eq!(progress, 1.);
            let mut options = gif::DecodeOptions::new();
            options.set_color_output(gif::ColorOutput::RGBA);
            let mut decoder = options.read_info(File::open(path).unwrap()).unwrap();
            for (color, ticks) in [(Color32::RED, 2), (second, 2), (Color32::BLUE, 3)] {
                let frame = decoder.read_next_frame().unwrap().unwrap();
                let center = (32 * 64 + 32) * 4;
                assert_eq!(frame.buffer[center..center + 4], color.to_array());
                assert_eq!(frame.delay, ticks);
            }
            assert!(decoder.read_next_frame().unwrap().is_none());
        }
    }

    #[test]
    fn phone_gif_decodes_with_expected_duration_and_honors_cancel() {
        let mut p = Project::new(
            "id",
            "gif",
            64,
            48,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        p.duration_frames = 30;
        let mut renderer = Renderer::new(p).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("export.gif");
        gif(&mut renderer, &path, |_| Ok(())).unwrap();
        let mut decoder = gif::DecodeOptions::new()
            .read_info(File::open(path).unwrap())
            .unwrap();
        let (mut count, mut ticks) = (0, 0);
        while let Some(frame) = decoder.read_next_frame().unwrap() {
            assert_eq!((frame.width, frame.height), (64, 48));
            count += 1;
            ticks += frame.delay;
        }
        assert_eq!((count, ticks), (30, 100));
        assert_eq!(
            gif(&mut renderer, &tmp.path().join("cancel.gif"), |_| Err(
                "cancel".into()
            )),
            Err("cancel".into())
        );
    }

    #[test]
    fn phone_gif_applies_motion_blur_samples() {
        use crate::animation::Channel;
        use crate::state::{LayerKind, TransformKeyframe};
        use eframe::egui::Color32;
        use exoalight_shared::project::Project;
        let mut p = Project::new(
            "blur",
            "blur",
            64,
            48,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        p.duration_frames = 4;
        let mut renderer = Renderer::new(p).unwrap();
        renderer
            .state
            .add_layer(LayerKind::Shape, "Box", "Rectangle", Color32::RED);
        let layer = &mut renderer.state.layers[0];
        layer.position = [0.2, 0.5];
        layer.scale = [0.25, 0.5];
        for (time_sec, x) in [(0., 0.2), (1. / 30., 0.8)] {
            layer.transform_keyframes.push(TransformKeyframe {
                channel: Channel::X,
                curve: Some(crate::animation::Curve::Preset(
                    crate::state::BorderShadowEasing::Linear,
                )),
                time_sec,
                shape: layer.shape.clone(),
                position: [x, 0.5],
                z: 0.,
                scale: layer.scale,
                rotation: 0.,
                rotation_x: 0.,
                rotation_y: 0.,
                skew_x: 0.,
                skew_y: 0.,
                aspect_lock: layer.aspect_lock,
            });
        }
        let tmp = tempfile::tempdir().unwrap();
        let single_path = tmp.path().join("single.gif");
        gif(&mut renderer, &single_path, |_| Ok(())).unwrap();
        renderer.state.set_motion_blur_samples(5);
        let blur_path = tmp.path().join("blur.gif");
        gif(&mut renderer, &blur_path, |_| Ok(())).unwrap();
        let frame = |path: &std::path::Path, index: usize| {
            let mut options = gif::DecodeOptions::new();
            options.set_color_output(gif::ColorOutput::RGBA);
            let mut decoder = options.read_info(File::open(path).unwrap()).unwrap();
            let mut frames = Vec::new();
            while let Some(frame) = decoder.read_next_frame().unwrap() {
                frames.push(frame.buffer.to_vec());
            }
            (frames.len(), frames[index].clone())
        };
        let (single_count, single) = frame(&single_path, 1);
        let (blur_count, blurred) = frame(&blur_path, 1);
        assert_eq!(single_count, blur_count);
        assert_ne!(single, blurred);
    }
}
