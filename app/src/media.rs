//! User-chosen visual assets are shared by Home, the editor, MCP and the renderer.
//! Each video has one embedded source. Timeline clips reference it by ID.
mod browser;
pub(crate) mod mp4;
mod picker;
mod video;

pub(crate) use browser::{overlay, poll, tray, Browser};
pub(crate) use picker::Picker;
pub(crate) use video::{PreviewDecoder, Videos};

use crate::state::{EditorState, Layer, LayerKind};
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui;
use exoalight_shared::project::{Clip, MediaKind, MediaRef, Rational, Track, TrackKind};
use image::ImageDecoder;
use std::{io::Cursor, sync::Arc};

const LIMIT: usize = 20 * 1024 * 1024;
const VIDEO: &str = "data:video/mp4;base64,";
const SIZE_ERROR: &str = "Choose a file between 1 byte and 20 MiB";

pub(crate) fn embedded(uri: &str) -> bool {
    uri.strip_prefix(VIDEO)
        .is_some_and(|data| !data.is_empty() && data.len() <= LIMIT.div_ceil(3) * 4)
}

pub(crate) fn raw(payload: &str) -> Result<Vec<u8>, String> {
    if payload.is_empty() || payload.len() > LIMIT.div_ceil(3) * 4 {
        return Err(SIZE_ERROR.into());
    }
    let bytes = STANDARD
        .decode(payload)
        .map_err(|_| "Invalid base64 media")?;
    if bytes.is_empty() || bytes.len() > LIMIT {
        return Err(SIZE_ERROR.into());
    }
    Ok(bytes)
}

pub(crate) fn bytes(uri: &str) -> Result<Vec<u8>, String> {
    raw(uri.strip_prefix(VIDEO).ok_or("Choose an embedded MP4")?)
}

pub(crate) fn validate_dimensions(w: u32, h: u32) -> Result<(), String> {
    if w == 0 || h == 0 || w > 8192 || h > 8192 || u64::from(w) * u64::from(h) > 32 * 1024 * 1024 {
        return Err("Choose media up to 8192 px per side and 32 megapixels".into());
    }
    Ok(())
}

pub(crate) fn decode_image(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    if bytes.len() > LIMIT {
        return Err(SIZE_ERROR.into());
    }
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let gif = reader.format() == Some(image::ImageFormat::Gif);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    validate_dimensions(w, h)?;
    if gif && u64::from(w) * u64::from(h) > 8_388_608 {
        return Err("Animated GIF exceeds 8 megapixels".into());
    }
    if decoder.total_bytes() > 128 * 1024 * 1024 {
        return Err("Decoded image exceeds 128 MiB".into());
    }
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    Ok(img)
}

#[derive(Clone)]
pub(crate) struct Asset {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub duration_ms: Option<u64>,
    pub fps: Option<f32>,
    has_audio: bool,
    uri: Arc<str>,
    // Keep a bounded preview until the user confirms. The original remains in uri.
    preview: Option<Arc<egui::ColorImage>>,
}

impl Asset {
    pub(crate) fn from_url(name: &str, url: &str) -> Result<Self, String> {
        let (header, payload) = url
            .split_once(',')
            .ok_or("Use an embedded image or MP4 data URL")?;
        if header.len() > 64
            || !(header == "data:video/mp4;base64"
                || header.starts_with("data:image/") && header.ends_with(";base64"))
        {
            return Err("Use an embedded image or MP4 data URL".into());
        }
        let asset = Self::read(name, raw(payload)?)?;
        if asset.duration_ms.is_some() != url.starts_with(VIDEO) {
            return Err("The file contents do not match the requested media type".into());
        }
        Ok(asset)
    }

    pub(crate) fn read(name: &str, bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.is_empty() || bytes.len() > LIMIT {
            return Err(SIZE_ERROR.into());
        }
        let mut uri = String::with_capacity(bytes.len().div_ceil(3) * 4 + 28);
        let mut duration_ms = None;
        let mut fps = None;
        let mut has_audio = false;
        let mut preview = None;
        let [width, height] = if let Ok(format) = image::guess_format(&bytes) {
            let mime = match format {
                image::ImageFormat::Png => "image/png",
                image::ImageFormat::Jpeg => "image/jpeg",
                image::ImageFormat::WebP => "image/webp",
                image::ImageFormat::Bmp => "image/bmp",
                image::ImageFormat::Gif => "image/gif",
                _ => return Err("Choose PNG, JPEG, WebP, BMP, GIF or MP4".into()),
            };
            let image = decode_image(&bytes)?;
            let dimensions = [image.width(), image.height()];
            let rgba = if image.width().max(image.height()) > 2048 {
                image.thumbnail(2048, 2048).into_rgba8()
            } else {
                image.into_rgba8()
            };
            preview = Some(Arc::new(egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                rgba.as_raw(),
            )));
            uri.push_str(&format!("data:{mime};base64,"));
            dimensions
        } else {
            let info = mp4::probe(&bytes)?;
            duration_ms = Some(info.duration_ms);
            fps = info.fps;
            has_audio = info.has_audio;
            uri.push_str(VIDEO);
            info.size
        };
        STANDARD.encode_string(&bytes, &mut uri);
        let name = if name.trim().is_empty() {
            "Media".to_string()
        } else {
            name.trim().chars().take(180).collect()
        };
        Ok(Self {
            name,
            width,
            height,
            duration_ms,
            fps,
            has_audio,
            uri: uri.into(),
            preview,
        })
    }

    pub(crate) fn insert(
        &self,
        ctx: &egui::Context,
        state: &mut EditorState,
    ) -> Result<String, String> {
        let fps = state.fps() as f64;
        let frame = (state.playhead_sec.max(0.) as f64 * fps).round() as u64;
        let start = (frame as f64 / fps) as f32;
        let (kind, shape, count) = if let Some(duration) = self.duration_ms {
            // Timestamps are rounded to the nearest millisecond by the
            // metadata probe. Cover a final partial frame without appending
            // a blank tick to an exact 24/30/60 fps clip.
            let frames = ((duration as f64 - 0.5) * fps / 1000.).ceil().max(1.) as u64;
            (MediaKind::Video, "Video", frames)
        } else {
            let frames = (state.duration_sec as f64 * fps).round() as u64;
            let left = frames.saturating_sub(frame);
            (
                MediaKind::Image,
                "media",
                if left == 0 {
                    (5. * fps).ceil() as u64
                } else {
                    left
                },
            )
        };
        let end_frame = frame
            .checked_add(count)
            .ok_or("Clip extends beyond timeline")?;
        let end = (end_frame as f64 / fps) as f32;
        if !end.is_finite() || end <= start {
            return Err("Invalid media duration".into());
        }
        let dimensions = [self.width, self.height];
        let mut layer = Layer::new(
            self.name.clone(),
            LayerKind::Media,
            shape,
            LayerKind::Media.timeline_color(),
            start,
            end,
        );
        layer.start_sec = start;
        layer.end_sec = end;
        layer.scale = [1., 1.];
        let id = layer.id.clone();
        state.record_history();
        let media = if let Some(asset) = state
            .project
            .media
            .iter()
            .find(|m| m.kind == kind && m.uri == self.uri)
        {
            asset.clone()
        } else {
            let asset = MediaRef {
                id: crate::state::unique_id("media"),
                uri: self.uri.clone(),
                kind,
                duration_ms: self.duration_ms,
                width: Some(self.width),
                height: Some(self.height),
                checksum_sha256: None,
            };
            state.project.media.push(asset.clone());
            asset
        };
        if kind == MediaKind::Video {
            state.project.metadata.insert(
                format!("exoalign.video.audio.{}", media.id),
                self.has_audio.into(),
            );
        } else {
            layer.source = Some(media.uri.clone());
            if let Some(preview) = &self.preview {
                let texture =
                    ctx.load_texture(&self.name, preview.clone(), egui::TextureOptions::LINEAR);
                state
                    .image_previews
                    .insert(id.clone(), (texture, dimensions));
            }
        }
        state.project.tracks.push(Track {
            id: id.clone(),
            name: self.name.clone(),
            kind: TrackKind::Video,
            muted: false,
            hidden: false,
            clips: vec![Clip {
                id: crate::state::unique_id("clip"),
                media_id: media.id,
                start_frame: frame,
                duration_frames: count,
                source_in_ms: 0,
                source_out_ms: self.duration_ms,
                playback_speed: Rational::ONE,
                reverse: false,
                effects: Vec::new(),
                keyframes: Default::default(),
            }],
        });
        state.duration_sec = state.duration_sec.max(end);
        state.project.duration_frames = state.project.duration_frames.max(end_frame);
        state.active_layers_mut().insert(0, layer);
        state.multi_select_mode = false;
        state.select_layer(Some(id.clone()));
        state.playing = false;
        state.dirty = true;
        state.status = Some(format!("Imported {}", self.name));
        Ok(id)
    }
}
