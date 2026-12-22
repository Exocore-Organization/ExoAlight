//! Timeline editing operations using integer frame positions.
use crate::project::{Clip, Effect, Keyframe, Project, ProjectError, Track};
use serde_json::Value;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TimelineError {
    MissingTrack(String),
    MissingClip(String),
    InvalidPosition,
    InvalidDuration,
    IdCollision(String),
    Project(ProjectError),
}

impl From<ProjectError> for TimelineError {
    fn from(value: ProjectError) -> Self {
        Self::Project(value)
    }
}

pub fn add_track(project: &mut Project, track: Track) -> Result<(), TimelineError> {
    if project.tracks.iter().any(|t| t.id == track.id) {
        return Err(TimelineError::IdCollision(track.id));
    }
    project.tracks.push(track);
    Ok(())
}

pub fn add_clip(project: &mut Project, track_id: &str, clip: Clip) -> Result<(), TimelineError> {
    if clip.duration_frames == 0 {
        return Err(TimelineError::InvalidDuration);
    }
    let project_duration = project.duration_frames;
    let track = project
        .tracks
        .iter_mut()
        .find(|t| t.id == track_id)
        .ok_or_else(|| TimelineError::MissingTrack(track_id.to_owned()))?;
    if track.clips.iter().any(|c| c.id == clip.id) {
        return Err(TimelineError::IdCollision(clip.id));
    }
    if clip.end_frame().map_or(true, |end| end > project_duration) {
        return Err(TimelineError::InvalidPosition);
    }
    track.clips.push(clip);
    track.clips.sort_by_key(|c| (c.start_frame, c.id.clone()));
    Ok(())
}

pub fn move_clip(
    project: &mut Project,
    track_id: &str,
    clip_id: &str,
    new_start: u64,
) -> Result<(), TimelineError> {
    let project_duration = project.duration_frames;
    let clip = find_clip_mut(project, track_id, clip_id)?;
    let end = new_start
        .checked_add(clip.duration_frames)
        .ok_or(TimelineError::InvalidPosition)?;
    if end > project_duration {
        return Err(TimelineError::InvalidPosition);
    }
    clip.start_frame = new_start;
    project
        .tracks
        .iter_mut()
        .find(|t| t.id == track_id)
        .unwrap()
        .clips
        .sort_by_key(|c| (c.start_frame, c.id.clone()));
    Ok(())
}

pub fn trim_end(
    project: &mut Project,
    track_id: &str,
    clip_id: &str,
    new_duration: u64,
) -> Result<(), TimelineError> {
    if new_duration == 0 {
        return Err(TimelineError::InvalidDuration);
    }
    let project_duration = project.duration_frames;
    let frame_rate = project.frame_rate;
    let clip = find_clip_mut(project, track_id, clip_id)?;
    if new_duration > clip.duration_frames
        || clip
            .start_frame
            .checked_add(new_duration)
            .map_or(true, |end| end > project_duration)
    {
        return Err(TimelineError::InvalidDuration);
    }
    let removed = clip.duration_frames - new_duration;
    let elapsed_ms = frame_delta_to_media_ms(
        frame_rate,
        removed,
        clip.playback_speed.numerator,
        clip.playback_speed.denominator,
    )
    .ok_or(TimelineError::InvalidDuration)?;
    if clip.reverse {
        if clip
            .source_in_ms
            .checked_add(elapsed_ms)
            .map_or(true, |start| {
                clip.source_out_ms.is_some_and(|end| start >= end)
            })
        {
            return Err(TimelineError::InvalidDuration);
        }
    } else if clip
        .source_out_ms
        .is_some_and(|end| end.saturating_sub(elapsed_ms) <= clip.source_in_ms)
    {
        return Err(TimelineError::InvalidDuration);
    }
    clip.duration_frames = new_duration;
    if clip.reverse {
        clip.source_in_ms = clip.source_in_ms.saturating_add(elapsed_ms);
    } else if let Some(end) = clip.source_out_ms {
        clip.source_out_ms = Some(end.saturating_sub(elapsed_ms));
    }
    trim_keys(&mut clip.keyframes, new_duration);
    for effect in &mut clip.effects {
        trim_keys(&mut effect.keyframes, new_duration);
    }
    Ok(())
}

pub fn trim_start(
    project: &mut Project,
    track_id: &str,
    clip_id: &str,
    frames_removed: u64,
) -> Result<(), TimelineError> {
    let fps = project.frame_rate;
    let clip = find_clip_mut(project, track_id, clip_id)?;
    if frames_removed == 0 || frames_removed >= clip.duration_frames {
        return Err(TimelineError::InvalidDuration);
    }
    let elapsed_ms = frame_delta_to_media_ms(
        fps,
        frames_removed,
        clip.playback_speed.numerator,
        clip.playback_speed.denominator,
    )
    .ok_or(TimelineError::InvalidDuration)?;
    if clip.reverse && clip.source_out_ms.is_none() {
        return Err(TimelineError::InvalidDuration);
    }
    if clip.reverse {
        let end = clip.source_out_ms.unwrap();
        if end.saturating_sub(elapsed_ms) <= clip.source_in_ms {
            return Err(TimelineError::InvalidDuration);
        }
    } else if clip
        .source_out_ms
        .is_some_and(|end| clip.source_in_ms.saturating_add(elapsed_ms) >= end)
    {
        return Err(TimelineError::InvalidDuration);
    }
    clip.start_frame = clip
        .start_frame
        .checked_add(frames_removed)
        .ok_or(TimelineError::InvalidPosition)?;
    clip.duration_frames -= frames_removed;
    if clip.reverse {
        let end = clip.source_out_ms.unwrap();
        clip.source_out_ms = Some(end - elapsed_ms);
    } else {
        clip.source_in_ms = clip.source_in_ms.saturating_add(elapsed_ms);
    }
    shift_keys(&mut clip.keyframes, frames_removed);
    for effect in &mut clip.effects {
        shift_keys(&mut effect.keyframes, frames_removed);
    }
    Ok(())
}

pub fn split_clip(
    project: &mut Project,
    track_id: &str,
    clip_id: &str,
    at_relative_frame: u64,
    right_id: impl Into<String>,
) -> Result<(), TimelineError> {
    let right_id = right_id.into();
    let fps = project.frame_rate;
    let track = project
        .tracks
        .iter_mut()
        .find(|t| t.id == track_id)
        .ok_or_else(|| TimelineError::MissingTrack(track_id.to_owned()))?;
    if track.clips.iter().any(|c| c.id == right_id) {
        return Err(TimelineError::IdCollision(right_id));
    }
    let index = track
        .clips
        .iter()
        .position(|c| c.id == clip_id)
        .ok_or_else(|| TimelineError::MissingClip(clip_id.to_owned()))?;
    let mut right = track.clips[index].clone();
    let left = &mut track.clips[index];
    if at_relative_frame == 0 || at_relative_frame >= left.duration_frames {
        return Err(TimelineError::InvalidPosition);
    }
    let offset_ms = frame_delta_to_media_ms(
        fps,
        at_relative_frame,
        left.playback_speed.numerator,
        left.playback_speed.denominator,
    )
    .ok_or(TimelineError::InvalidPosition)?;
    if left.reverse && left.source_out_ms.is_none() {
        return Err(TimelineError::InvalidPosition);
    }
    right.id = right_id;
    right.start_frame = left
        .start_frame
        .checked_add(at_relative_frame)
        .ok_or(TimelineError::InvalidPosition)?;
    right.duration_frames = left.duration_frames - at_relative_frame;
    left.duration_frames = at_relative_frame;
    if left.reverse {
        let out = left.source_out_ms.ok_or(TimelineError::InvalidPosition)?;
        right.source_out_ms = Some(out);
        right.source_in_ms = out.saturating_sub(offset_ms);
        left.source_out_ms = Some(right.source_in_ms);
    } else {
        right.source_in_ms = left.source_in_ms.saturating_add(offset_ms);
        left.source_out_ms = Some(right.source_in_ms);
    }
    split_keys(&mut left.keyframes, &mut right.keyframes, at_relative_frame);
    for (l, r) in left.effects.iter_mut().zip(right.effects.iter_mut()) {
        split_keys(&mut l.keyframes, &mut r.keyframes, at_relative_frame);
    }
    track.clips.push(right);
    track.clips.sort_by_key(|c| (c.start_frame, c.id.clone()));
    Ok(())
}

pub fn set_effects(
    project: &mut Project,
    track_id: &str,
    clip_id: &str,
    effects: Vec<Effect>,
) -> Result<(), TimelineError> {
    find_clip_mut(project, track_id, clip_id)?.effects = effects;
    Ok(())
}

pub fn set_keyframe(
    project: &mut Project,
    track_id: &str,
    clip_id: &str,
    property: &str,
    frame: u64,
    value: Value,
) -> Result<(), TimelineError> {
    let clip = find_clip_mut(project, track_id, clip_id)?;
    if frame >= clip.duration_frames {
        return Err(TimelineError::InvalidPosition);
    }
    let keys = clip.keyframes.entry(property.to_owned()).or_default();
    match keys.binary_search_by_key(&frame, |key| key.frame) {
        Ok(index) => keys[index].value = value,
        Err(index) => keys.insert(
            index,
            Keyframe {
                frame,
                value,
                interpolation: Default::default(),
            },
        ),
    }
    Ok(())
}

fn find_clip_mut<'a>(
    project: &'a mut Project,
    track_id: &str,
    clip_id: &str,
) -> Result<&'a mut Clip, TimelineError> {
    project
        .tracks
        .iter_mut()
        .find(|t| t.id == track_id)
        .ok_or_else(|| TimelineError::MissingTrack(track_id.to_owned()))?
        .clips
        .iter_mut()
        .find(|c| c.id == clip_id)
        .ok_or_else(|| TimelineError::MissingClip(clip_id.to_owned()))
}

fn frame_delta_to_media_ms(
    fps: crate::project::FrameRate,
    frames: u64,
    speed_num: u32,
    speed_den: u32,
) -> Option<u64> {
    if fps.numerator == 0 || speed_den == 0 {
        return None;
    }
    let n = (frames as u128)
        .checked_mul(fps.denominator as u128)?
        .checked_mul(1000)?
        .checked_mul(speed_num as u128)?;
    let d = (fps.numerator as u128).checked_mul(speed_den as u128)?;
    u64::try_from(n / d).ok()
}

fn shift_keys(map: &mut std::collections::BTreeMap<String, Vec<Keyframe>>, frames: u64) {
    for keys in map.values_mut() {
        keys.retain_mut(|key| {
            if key.frame < frames {
                false
            } else {
                key.frame -= frames;
                true
            }
        });
    }
    map.retain(|_, keys| !keys.is_empty());
}

fn trim_keys(map: &mut std::collections::BTreeMap<String, Vec<Keyframe>>, duration: u64) {
    for keys in map.values_mut() {
        keys.retain(|key| key.frame < duration);
    }
    map.retain(|_, keys| !keys.is_empty());
}

fn split_keys(
    left: &mut std::collections::BTreeMap<String, Vec<Keyframe>>,
    right: &mut std::collections::BTreeMap<String, Vec<Keyframe>>,
    frame: u64,
) {
    right.clear();
    for (property, keys) in left.iter_mut() {
        let mut right_keys = Vec::new();
        keys.retain_mut(|key| {
            if key.frame >= frame {
                key.frame -= frame;
                right_keys.push(key.clone());
                false
            } else {
                true
            }
        });
        if !right_keys.is_empty() {
            right.insert(property.clone(), right_keys);
        }
    }
    left.retain(|_, keys| !keys.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{FrameRate, MediaKind, MediaRef, Rational, TrackKind};

    fn project() -> Project {
        let mut project = Project::new(
            "p1",
            "Timeline",
            1280,
            720,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        project.duration_frames = 120;
        project.media.push(MediaRef {
            id: "m1".into(),
            uri: "clip.mp4".into(),
            kind: MediaKind::Video,
            duration_ms: Some(4_000),
            width: Some(1280),
            height: Some(720),
            checksum_sha256: None,
        });
        project.tracks.push(Track {
            id: "v1".into(),
            name: "Video 1".into(),
            kind: TrackKind::Video,
            muted: false,
            hidden: false,
            clips: vec![Clip {
                id: "c1".into(),
                media_id: "m1".into(),
                start_frame: 0,
                duration_frames: 60,
                source_in_ms: 0,
                source_out_ms: Some(2_000),
                playback_speed: Rational::ONE,
                reverse: false,
                effects: vec![],
                keyframes: Default::default(),
            }],
        });
        project
    }

    #[test]
    fn split_preserves_timing_and_source_ranges() {
        let mut p = project();
        split_clip(&mut p, "v1", "c1", 30, "c2").unwrap();
        let clips = &p.tracks[0].clips;
        let left = clips.iter().find(|c| c.id == "c1").unwrap();
        let right = clips.iter().find(|c| c.id == "c2").unwrap();
        assert_eq!(
            (left.duration_frames, left.source_out_ms),
            (30, Some(1_000))
        );
        assert_eq!(
            (right.start_frame, right.duration_frames, right.source_in_ms),
            (30, 30, 1_000)
        );
        assert!(p.validate().is_ok());
    }

    #[test]
    fn invalid_move_does_not_change_clip_position() {
        let mut p = project();
        assert!(move_clip(&mut p, "v1", "c1", 80).is_err());
        assert_eq!(p.tracks[0].clips[0].start_frame, 0);
    }
}
