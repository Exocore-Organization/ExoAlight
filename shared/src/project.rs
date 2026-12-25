//! Fresh, frame-based project schema for the Linux-first ExoAlight editor.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FrameRate {
    pub numerator: u32,
    pub denominator: u32,
}

impl FrameRate {
    pub fn frames_to_millis(self, frames: u64) -> Option<u64> {
        if self.numerator == 0 || self.denominator == 0 {
            return None;
        }
        let value = (frames as u128)
            .checked_mul(self.denominator as u128)?
            .checked_mul(1000)?
            / self.numerator as u128;
        u64::try_from(value).ok()
    }

    pub fn millis_to_frames(self, millis: u64) -> Option<u64> {
        if self.numerator == 0 || self.denominator == 0 {
            return None;
        }
        let value = (millis as u128).checked_mul(self.numerator as u128)?
            / (self.denominator as u128 * 1000);
        u64::try_from(value).ok()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Rational {
    pub numerator: u32,
    pub denominator: u32,
}

impl Rational {
    pub const ONE: Self = Self {
        numerator: 1,
        denominator: 1,
    };

    pub fn validate(self) -> bool {
        self.numerator > 0 && self.denominator > 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Video,
    Audio,
    Overlay,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Video,
    Audio,
    Image,
    Generated,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MediaRef {
    pub id: String,
    pub uri: std::sync::Arc<str>,
    pub kind: MediaKind,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub checksum_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    pub frame: u64,
    pub value: Value,
    #[serde(default)]
    pub interpolation: Interpolation,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    #[default]
    Linear,
    Hold,
    Bezier,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub id: String,
    pub effect_type: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_effect_strength")]
    pub strength: f32,
    #[serde(default)]
    pub parameters: BTreeMap<String, Value>,
    #[serde(default)]
    pub keyframes: BTreeMap<String, Vec<Keyframe>>,
}

fn default_effect_strength() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    pub media_id: String,
    pub start_frame: u64,
    pub duration_frames: u64,
    #[serde(default)]
    pub source_in_ms: u64,
    #[serde(default)]
    pub source_out_ms: Option<u64>,
    #[serde(default = "one")]
    pub playback_speed: Rational,
    #[serde(default)]
    pub reverse: bool,
    #[serde(default)]
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub keyframes: BTreeMap<String, Vec<Keyframe>>,
}

fn one() -> Rational {
    Rational::ONE
}

impl Clip {
    pub fn end_frame(&self) -> Option<u64> {
        self.start_frame.checked_add(self.duration_frames)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub kind: TrackKind,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub clips: Vec<Clip>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format_version: u32,
    pub id: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate: FrameRate,
    pub duration_frames: u64,
    #[serde(default)]
    pub media: Vec<MediaRef>,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub metadata: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProjectError {
    EmptyId(&'static str),
    DuplicateId(String),
    InvalidFrameRate,
    InvalidDimensions,
    EmptyClip(String),
    ClipOutsideProject(String),
    MissingMedia {
        clip: String,
        media: String,
    },
    InvalidPlaybackSpeed(String),
    InvalidSourceRange(String),
    DuplicateKeyframe {
        clip: String,
        property: String,
        frame: u64,
    },
    InvalidEffect(String),
}

impl Project {
    pub const CURRENT_FORMAT: u32 = 1;

    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        width: u32,
        height: u32,
        frame_rate: FrameRate,
    ) -> Self {
        Self {
            format_version: Self::CURRENT_FORMAT,
            id: id.into(),
            title: title.into(),
            width,
            height,
            frame_rate,
            duration_frames: 0,
            media: Vec::new(),
            tracks: Vec::new(),
            metadata: BTreeMap::new(),
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    pub fn validate(&self) -> Result<(), ProjectError> {
        if self.id.trim().is_empty() {
            return Err(ProjectError::EmptyId("project"));
        }
        if self.width == 0 || self.height == 0 {
            return Err(ProjectError::InvalidDimensions);
        }
        if self.frame_rate.numerator == 0 || self.frame_rate.denominator == 0 {
            return Err(ProjectError::InvalidFrameRate);
        }
        let mut ids = std::collections::HashSet::new();
        for media in &self.media {
            if media.id.trim().is_empty() {
                return Err(ProjectError::EmptyId("media"));
            }
            if !ids.insert(media.id.as_str()) {
                return Err(ProjectError::DuplicateId(media.id.clone()));
            }
        }
        let media_ids: std::collections::HashSet<&str> =
            self.media.iter().map(|m| m.id.as_str()).collect();
        ids.clear();
        for track in &self.tracks {
            if track.id.trim().is_empty() {
                return Err(ProjectError::EmptyId("track"));
            }
            if !ids.insert(track.id.as_str()) {
                return Err(ProjectError::DuplicateId(track.id.clone()));
            }
            let mut clip_ids = std::collections::HashSet::new();
            for clip in &track.clips {
                if clip.id.trim().is_empty() {
                    return Err(ProjectError::EmptyId("clip"));
                }
                if !clip_ids.insert(clip.id.as_str()) {
                    return Err(ProjectError::DuplicateId(clip.id.clone()));
                }
                if clip.duration_frames == 0 {
                    return Err(ProjectError::EmptyClip(clip.id.clone()));
                }
                if clip
                    .end_frame()
                    .map_or(true, |end| end > self.duration_frames)
                {
                    return Err(ProjectError::ClipOutsideProject(clip.id.clone()));
                }
                if !media_ids.contains(clip.media_id.as_str()) {
                    return Err(ProjectError::MissingMedia {
                        clip: clip.id.clone(),
                        media: clip.media_id.clone(),
                    });
                }
                if !clip.playback_speed.validate() {
                    return Err(ProjectError::InvalidPlaybackSpeed(clip.id.clone()));
                }
                if clip
                    .source_out_ms
                    .is_some_and(|end| end <= clip.source_in_ms)
                {
                    return Err(ProjectError::InvalidSourceRange(clip.id.clone()));
                }
                validate_keys(&clip.id, &clip.keyframes)?;
                let mut effect_ids = std::collections::HashSet::new();
                for effect in &clip.effects {
                    if effect.id.trim().is_empty() || effect.effect_type.trim().is_empty() {
                        return Err(ProjectError::InvalidEffect(clip.id.clone()));
                    }
                    if !effect_ids.insert(effect.id.as_str()) {
                        return Err(ProjectError::DuplicateId(effect.id.clone()));
                    }
                    for (property, keys) in &effect.keyframes {
                        validate_key_list(&clip.id, property, keys)?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn validate_keys(clip: &str, map: &BTreeMap<String, Vec<Keyframe>>) -> Result<(), ProjectError> {
    for (property, keys) in map {
        validate_key_list(clip, property, keys)?;
    }
    Ok(())
}

fn validate_key_list(clip: &str, property: &str, keys: &[Keyframe]) -> Result<(), ProjectError> {
    let mut previous = None;
    for key in keys {
        if previous.is_some_and(|frame| frame >= key.frame) {
            return Err(ProjectError::DuplicateKeyframe {
                clip: clip.to_owned(),
                property: property.to_owned(),
                frame: key.frame,
            });
        }
        previous = Some(key.frame);
    }
    Ok(())
}
