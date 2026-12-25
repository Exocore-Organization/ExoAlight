//! Import common clip timing/media data from legacy scene XML into the new model.
use crate::legacy_xml::{XmlError, XmlNode};
use crate::project::{
    Clip, Effect, FrameRate, Keyframe, MediaKind, MediaRef, Project, ProjectError, Rational, Track,
    TrackKind,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug)]
pub struct ImportedLegacyProject {
    pub project: Project,
    /// Retained tree for unknown legacy properties until their Rust equivalent exists.
    pub original_scene: XmlNode,
}

#[derive(Debug)]
pub enum LegacyImportError {
    Xml(XmlError),
    Invalid(ProjectError),
    WrongRoot,
}
impl fmt::Display for LegacyImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(e) => write!(f, "legacy scene XML: {e}"),
            Self::Invalid(e) => write!(f, "imported project is invalid: {e:?}"),
            Self::WrongRoot => f.write_str("legacy project root must be <scene>"),
        }
    }
}
impl std::error::Error for LegacyImportError {}
impl From<XmlError> for LegacyImportError {
    fn from(value: XmlError) -> Self {
        Self::Xml(value)
    }
}

pub const LAYER_TAGS: &[&str] = &[
    "shape",
    "text",
    "drawing",
    "embedScene",
    "camera",
    "audio",
    "nullobj",
    "model",
    "light",
];

pub fn import_scene_xml(xml: &str) -> Result<ImportedLegacyProject, LegacyImportError> {
    let root = XmlNode::parse(xml)?;
    if root.name != "scene" {
        return Err(LegacyImportError::WrongRoot);
    }
    let fps = root
        .attr("fps")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(30);
    let fps = FrameRate {
        numerator: fps,
        denominator: 1,
    };
    let width = root
        .attr("width")
        .and_then(|v| v.parse().ok())
        .filter(|v| *v > 0)
        .unwrap_or(1080);
    let height = root
        .attr("height")
        .and_then(|v| v.parse().ok())
        .filter(|v| *v > 0)
        .unwrap_or(1080);
    let title = root.attr("title").unwrap_or("").to_owned();
    let id = format!("legacy-{:016x}", hash_bytes(xml.as_bytes()));
    let mut project = Project::new(id, title, width, height, fps);
    let mut media_by_uri = BTreeMap::<String, String>::new();
    for node in root.children.iter().filter(|n| n.name == "media") {
        let Some(uri) = node.attr("uri").filter(|u| !u.is_empty()) else {
            continue;
        };
        if media_by_uri.contains_key(uri) {
            continue;
        }
        let media_id = format!("media-{:016x}", hash_bytes(uri.as_bytes()));
        let kind = media_kind(node.attr("type").unwrap_or(""), uri);
        project.media.push(MediaRef {
            id: media_id.clone(),
            uri: uri.into(),
            kind,
            duration_ms: node
                .attr("duration")
                .and_then(|v| v.parse().ok())
                .filter(|v| *v > 0),
            width: node.attr("width").and_then(|v| v.parse().ok()),
            height: node.attr("height").and_then(|v| v.parse().ok()),
            checksum_sha256: None,
        });
        media_by_uri.insert(uri.to_owned(), media_id);
    }
    let total_ms = root
        .attr("totalTime")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0_i64);
    let mut max_end = if total_ms > 0 {
        frame_at(total_ms, fps).saturating_add(1)
    } else {
        0
    };
    for (index, node) in root
        .children
        .iter()
        .filter(|n| LAYER_TAGS.contains(&n.name.as_str()))
        .enumerate()
    {
        let legacy_id = node.attr("id").unwrap_or("");
        let clip_id = format!(
            "layer-{}-{index}",
            if legacy_id.is_empty() {
                "unnamed"
            } else {
                legacy_id
            }
        );
        let start_ms = node
            .attr("startTime")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0_i64)
            .max(0);
        let end_ms = node
            .attr("endTime")
            .and_then(|v| v.parse().ok())
            .unwrap_or(start_ms + 1)
            .max(start_ms);
        let start_frame = frame_at(start_ms, fps);
        let last_frame = frame_at(end_ms, fps);
        let duration_frames = last_frame
            .saturating_sub(start_frame)
            .saturating_add(1)
            .max(1);
        max_end = max_end.max(start_frame.saturating_add(duration_frames));
        let uri = node
            .attr("src")
            .or_else(|| node.attr("fillVideo"))
            .or_else(|| node.attr("fillImage"));
        let uri = uri
            .map(str::to_owned)
            .unwrap_or_else(|| format!("generated://{clip_id}"));
        let kind = if node.name == "audio" {
            MediaKind::Audio
        } else if node.attr("fillVideo").is_some() {
            MediaKind::Video
        } else if node.attr("fillImage").is_some() {
            MediaKind::Image
        } else if node.attr("src").is_some() {
            media_kind("", &uri)
        } else {
            MediaKind::Generated
        };
        let media_id = if let Some(id) = media_by_uri.get(&uri) {
            id.clone()
        } else {
            let id = format!("media-{:016x}", hash_bytes(uri.as_bytes()));
            project.media.push(MediaRef {
                id: id.clone(),
                uri: uri.clone().into(),
                kind,
                duration_ms: None,
                width: None,
                height: None,
                checksum_sha256: None,
            });
            media_by_uri.insert(uri.clone(), id.clone());
            id
        };
        let speed_raw = node
            .child("speedMap")
            .and_then(|n| n.attr("value"))
            .or_else(|| node.attr("speed"))
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v != 0.0)
            .unwrap_or(1.0);
        let reverse = node.attr("reverse") == Some("true") || speed_raw < 0.0;
        let speed = rational(speed_raw.abs());
        let source_in = node
            .attr("inTime")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0_i64)
            .max(0) as u64;
        let source_out = node
            .attr("outTime")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v >= 0)
            .map(|v| v as u64);
        let effects = node
            .children
            .iter()
            .filter(|child| child.name == "effect")
            .enumerate()
            .map(|(i, e)| parse_effect(e, i))
            .collect();
        let clip = Clip {
            id: clip_id.clone(),
            media_id,
            start_frame,
            duration_frames,
            source_in_ms: source_in,
            source_out_ms: source_out,
            playback_speed: speed,
            reverse,
            effects,
            keyframes: BTreeMap::<String, Vec<Keyframe>>::new(),
        };
        let track_kind = if node.name == "audio" {
            TrackKind::Audio
        } else if kind == MediaKind::Video {
            TrackKind::Video
        } else {
            TrackKind::Overlay
        };
        let name = node
            .attr("name")
            .or_else(|| node.attr("title"))
            .unwrap_or(&node.name)
            .to_owned();
        project.tracks.push(Track {
            id: format!("track-{index}"),
            name,
            kind: track_kind,
            muted: false,
            hidden: false,
            clips: vec![clip],
        });
    }
    project.duration_frames = max_end;
    for (key, value) in &root.attributes {
        project
            .metadata
            .insert(format!("legacy.{key}"), Value::String(value.clone()));
    }
    project.validate().map_err(LegacyImportError::Invalid)?;
    Ok(ImportedLegacyProject {
        project,
        original_scene: root,
    })
}

fn parse_effect(node: &XmlNode, index: usize) -> Effect {
    let effect_type = node
        .attr("type")
        .or_else(|| node.attr("name"))
        .or_else(|| node.attr("id"))
        .unwrap_or("unknown")
        .to_owned();
    let mut parameters = BTreeMap::new();
    for (key, value) in &node.attributes {
        if !matches!(key.as_str(), "id" | "type" | "name" | "enabled") {
            parameters.insert(key.clone(), parse_value(value));
        }
    }
    for child in &node.children {
        if child.name == "param" {
            if let (Some(key), Some(value)) = (child.attr("name"), child.attr("value")) {
                parameters.insert(key.to_owned(), parse_value(value));
            }
        }
    }
    Effect {
        id: node
            .attr("id")
            .map(str::to_owned)
            .unwrap_or_else(|| format!("effect-{index}")),
        effect_type,
        enabled: node.attr("enabled") != Some("false"),
        strength: node
            .attr("strength")
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| value.is_finite())
            .unwrap_or(1.0),
        parameters,
        keyframes: BTreeMap::new(),
    }
}

fn parse_value(value: &str) -> Value {
    if value == "true" {
        Value::Bool(true)
    } else if value == "false" {
        Value::Bool(false)
    } else if let Ok(number) = value.parse::<i64>() {
        Value::from(number)
    } else if let Ok(number) = value.parse::<f64>() {
        serde_json::Number::from_f64(number)
            .map(Value::Number)
            .unwrap_or_else(|| Value::String(value.to_owned()))
    } else {
        Value::String(value.to_owned())
    }
}
fn media_kind(kind: &str, uri: &str) -> MediaKind {
    match kind.to_ascii_lowercase().as_str() {
        "audio" | "sound" => MediaKind::Audio,
        "video" | "movie" => MediaKind::Video,
        "image" | "picture" => MediaKind::Image,
        _ => match uri
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "mp4" | "mov" | "mkv" | "webm" | "avi" => MediaKind::Video,
            "mp3" | "wav" | "m4a" | "aac" | "flac" | "ogg" => MediaKind::Audio,
            _ => MediaKind::Image,
        },
    }
}
fn rational(speed: f64) -> Rational {
    let scaled = (speed.clamp(0.001, 100.0) * 10_000.0).round() as u32;
    let divisor = gcd(scaled, 10_000);
    Rational {
        numerator: scaled / divisor,
        denominator: 10_000 / divisor,
    }
}
fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a.max(1)
}
fn frame_at(ms: i64, fps: FrameRate) -> u64 {
    let ms = ms.max(0) as u128;
    let n = (ms + 1) * fps.numerator as u128 + 999;
    (n / (fps.denominator as u128 * 1000))
        .saturating_sub(1)
        .min(u64::MAX as u128) as u64
}
fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_legacy_project_metadata_timing_and_media() {
        let xml="<scene title='Demo' width='1280' height='720' fps='30' totalTime='1999'><media uri='file.mp4' type='video' duration='2000'/><shape id='1' name='Clip' startTime='0' endTime='999' fillVideo='file.mp4' speed='1'/></scene>";
        let imported = import_scene_xml(xml).unwrap();
        let project = imported.project;
        assert_eq!(
            (project.width, project.height, project.frame_rate.numerator),
            (1280, 720, 30)
        );
        assert_eq!(project.tracks[0].clips[0].duration_frames, 30);
        assert_eq!(project.duration_frames, 60);
        assert_eq!(project.media.len(), 1);
        assert_eq!(project.metadata["legacy.title"], "Demo");
        assert_eq!(imported.original_scene.name, "scene");
    }
}
