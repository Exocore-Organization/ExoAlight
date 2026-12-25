//! CPU timeline compositor. Media decoding is injected through `FrameSource`,
//! keeping this core independent of native codec libraries.
use crate::project::{FrameRate, MediaKind, MediaRef, Project, TrackKind};
use crate::render::{Adjustments, Frame, FrameError};
use serde_json::Value;
use std::fmt;

pub trait FrameSource {
    fn decode_video_frame(
        &mut self,
        media: &MediaRef,
        media_time_ms: u64,
    ) -> Result<Option<Frame>, String>;
}

#[derive(Debug)]
pub enum ComposeError {
    InvalidProject(crate::project::ProjectError),
    Frame(FrameError),
    Source(String),
    InvalidFrameRate,
}
impl fmt::Display for ComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProject(e) => write!(f, "project is invalid: {e:?}"),
            Self::Frame(e) => write!(f, "frame operation failed: {e}"),
            Self::Source(e) => write!(f, "media source failed: {e}"),
            Self::InvalidFrameRate => f.write_str("project frame rate is invalid"),
        }
    }
}
impl std::error::Error for ComposeError {}
impl From<FrameError> for ComposeError {
    fn from(v: FrameError) -> Self {
        Self::Frame(v)
    }
}

pub fn compose_frame<S: FrameSource>(
    project: &Project,
    frame_index: u64,
    background: [u8; 4],
    source: &mut S,
) -> Result<Frame, ComposeError> {
    project.validate().map_err(ComposeError::InvalidProject)?;
    if project.frame_rate.numerator == 0 || project.frame_rate.denominator == 0 {
        return Err(ComposeError::InvalidFrameRate);
    }
    let mut output = Frame::solid(project.width, project.height, background)?;
    for track in &project.tracks {
        if track.hidden || track.kind == TrackKind::Audio {
            continue;
        }
        for clip in &track.clips {
            let clip_end = clip.start_frame.saturating_add(clip.duration_frames);
            if frame_index < clip.start_frame || frame_index >= clip_end {
                continue;
            }
            let Some(media) = project.media.iter().find(|media| media.id == clip.media_id) else {
                continue;
            };
            if matches!(media.kind, MediaKind::Audio | MediaKind::Generated) {
                continue;
            }
            let local = frame_index - clip.start_frame;
            let project_ms = frames_to_ms(local, project.frame_rate)?;
            let source_delta = scale_duration(
                project_ms,
                clip.playback_speed.numerator,
                clip.playback_speed.denominator,
            );
            let media_time = if clip.reverse {
                clip.source_out_ms
                    .unwrap_or(clip.source_in_ms)
                    .saturating_sub(source_delta)
            } else {
                clip.source_in_ms.saturating_add(source_delta)
            };
            let media_time = clip
                .source_out_ms
                .map_or(media_time, |end| media_time.min(end.saturating_sub(1)));
            let Some(mut layer) = source
                .decode_video_frame(media, media_time)
                .map_err(ComposeError::Source)?
            else {
                continue;
            };
            apply_effect_adjustments(clip, local, &mut layer);
            let opacity = keyframe_value(clip.keyframes.get("opacity"), local)
                .unwrap_or(1.0)
                .clamp(0.0, 1.0);
            let opacity = (opacity * 255.0).round() as u8;
            let fit = layer.resize_bilinear(project.width, project.height)?;
            output.composite_over(&fit, 0, 0, opacity);
        }
    }
    Ok(output)
}

fn frames_to_ms(frames: u64, rate: FrameRate) -> Result<u64, ComposeError> {
    if rate.numerator == 0 || rate.denominator == 0 {
        return Err(ComposeError::InvalidFrameRate);
    }
    let ms = (frames as u128)
        .saturating_mul(rate.denominator as u128)
        .saturating_mul(1000)
        / (rate.numerator as u128);
    Ok(ms.min(u64::MAX as u128) as u64)
}
fn scale_duration(ms: u64, numerator: u32, denominator: u32) -> u64 {
    if denominator == 0 {
        return u64::MAX;
    }
    ((ms as u128).saturating_mul(numerator as u128) / (denominator as u128)).min(u64::MAX as u128)
        as u64
}
fn number(value: &Value) -> Option<f32> {
    value
        .as_f64()
        .map(|v| v as f32)
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|v| v.is_finite())
}

fn keyframe_value(keys: Option<&Vec<crate::project::Keyframe>>, frame: u64) -> Option<f32> {
    let keys = keys?;
    if keys.is_empty() {
        return None;
    }
    let first = &keys[0];
    if frame <= first.frame {
        return number(&first.value);
    }
    for pair in keys.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if frame <= b.frame {
            let av = number(&a.value)?;
            let bv = number(&b.value)?;
            if a.interpolation == crate::project::Interpolation::Hold || b.frame == a.frame {
                return Some(av);
            }
            let t = (frame - a.frame) as f32 / (b.frame - a.frame) as f32;
            return Some(av + (bv - av) * t);
        }
    }
    keys.last().and_then(|key| number(&key.value))
}

fn apply_effect_adjustments(clip: &crate::project::Clip, frame: u64, image: &mut Frame) {
    for effect in &clip.effects {
        if !effect.enabled {
            continue;
        }
        let mut params = Adjustments {
            brightness: effect
                .parameters
                .get("brightness")
                .and_then(number)
                .unwrap_or(0.0),
            contrast: effect
                .parameters
                .get("contrast")
                .and_then(number)
                .unwrap_or(0.0),
            saturation: effect
                .parameters
                .get("saturation")
                .and_then(number)
                .unwrap_or(1.0),
        };
        if let Some(value) = effect
            .keyframes
            .get("brightness")
            .and_then(|keys| keyframe_value(Some(keys), frame))
        {
            params.brightness = value;
        }
        if let Some(value) = effect
            .keyframes
            .get("contrast")
            .and_then(|keys| keyframe_value(Some(keys), frame))
        {
            params.contrast = value;
        }
        if let Some(value) = effect
            .keyframes
            .get("saturation")
            .and_then(|keys| keyframe_value(Some(keys), frame))
        {
            params.saturation = value;
        }
        if params
            != (Adjustments {
                brightness: 0.0,
                contrast: 0.0,
                saturation: 1.0,
            })
        {
            image.adjust(params);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Clip, FrameRate, MediaRef, Project, Rational, Track, TrackKind};

    struct SolidSource;
    impl FrameSource for SolidSource {
        fn decode_video_frame(&mut self, _: &MediaRef, _: u64) -> Result<Option<Frame>, String> {
            Ok(Some(Frame::solid(1, 1, [20, 40, 60, 255]).unwrap()))
        }
    }
    #[test]
    fn composes_active_media_to_project_dimensions() {
        let mut project = Project::new(
            "p",
            "preview",
            2,
            2,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        project.duration_frames = 10;
        project.media.push(MediaRef {
            id: "m".into(),
            uri: "clip.mp4".into(),
            kind: MediaKind::Video,
            duration_ms: None,
            width: None,
            height: None,
            checksum_sha256: None,
        });
        project.tracks.push(Track {
            id: "v".into(),
            name: "video".into(),
            kind: TrackKind::Video,
            muted: false,
            hidden: false,
            clips: vec![Clip {
                id: "c".into(),
                media_id: "m".into(),
                start_frame: 2,
                duration_frames: 5,
                source_in_ms: 100,
                source_out_ms: Some(500),
                playback_speed: Rational::ONE,
                reverse: false,
                effects: vec![],
                keyframes: Default::default(),
            }],
        });
        let mut source = SolidSource;
        assert_eq!(
            compose_frame(&project, 1, [0, 0, 0, 255], &mut source)
                .unwrap()
                .pixels()[0],
            0
        );
        let rendered = compose_frame(&project, 2, [0, 0, 0, 255], &mut source).unwrap();
        assert_eq!((rendered.width(), rendered.height()), (2, 2));
        assert_eq!(&rendered.pixels()[0..3], &[20, 40, 60]);
    }
}
