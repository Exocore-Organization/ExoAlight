pub(crate) mod timing;
use eframe::egui::Color32;
use exoalight_shared::effects::EffectCatalog;
use exoalight_shared::project::{Effect, MediaRef, Project, Track};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn bundled_catalog() -> Result<&'static EffectCatalog, String> {
    static CATALOG: std::sync::LazyLock<Result<EffectCatalog, String>> =
        std::sync::LazyLock::new(|| EffectCatalog::bundled().map_err(|e| e.to_string()));
    CATALOG.as_ref().map_err(Clone::clone)
}

pub(crate) const PREVIEW_QUALITY_AUTO: f32 = -1.0;

/// Convert the saved preview-quality preset to an actual render scale. Auto
/// uses a lighter scale while playing and full quality when paused.
pub(crate) fn preview_quality_scale(setting: f32, playing: bool) -> f32 {
    if setting.is_nan() || setting < 0.0 {
        if playing { 0.5 } else { 1.0 }
    } else if setting >= 0.99 {
        1.0
    } else if setting >= 0.74 {
        0.75
    } else if setting >= 0.49 {
        0.5
    } else {
        0.25
    }
}

pub(crate) fn preview_quality_name(setting: f32) -> &'static str {
    if setting.is_nan() || setting < 0.0 {
        "Auto"
    } else if setting >= 0.99 {
        "Full"
    } else if setting >= 0.74 {
        "3/4"
    } else if setting >= 0.49 {
        "1/2"
    } else {
        "1/4"
    }
}

pub(crate) fn next_preview_quality(setting: f32) -> f32 {
    if setting.is_nan() || setting < 0.0 {
        1.0
    } else if setting >= 0.99 {
        0.75
    } else if setting >= 0.74 {
        0.5
    } else if setting >= 0.49 {
        0.25
    } else {
        PREVIEW_QUALITY_AUTO
    }
}

pub(crate) const MOTION_BLUR_METADATA_KEY: &str = "exoalign.motion_blur_samples";
pub(crate) const DEFAULT_MOTION_BLUR_SAMPLES: u8 = 6;
pub(crate) const MAX_MOTION_BLUR_SAMPLES: u8 = 16;

/// Read the project motion-blur sample count. Missing, malformed, zero and
/// oversized values are clamped to a usable range shared by preview and export.
pub(crate) fn motion_blur_samples_from_metadata(
    metadata: &std::collections::BTreeMap<String, serde_json::Value>,
) -> u8 {
    let value = metadata.get(MOTION_BLUR_METADATA_KEY);
    let Some(value) = value else { return 1 };
    let samples = if let Some(n) = value.as_u64() {
        n.min(u64::from(MAX_MOTION_BLUR_SAMPLES)) as u8
    } else if let Some(f) = value.as_f64() {
        if !f.is_finite() || f < 1. {
            1
        } else {
            f.round().min(f64::from(MAX_MOTION_BLUR_SAMPLES)) as u8
        }
    } else {
        1
    };
    samples.max(1)
}

pub(crate) const LAYERS_METADATA_KEY: &str = "exoalign.editor.layers";
const MARKERS_METADATA_KEY: &str = "exoalign.editor.markers";
pub(crate) const PLAYHEAD_METADATA_KEY: &str = "exoalign.editor.playhead_frame";
const LAYER_PRESETS_METADATA_KEY: &str = "exoalign.editor.layer_presets";
const FOG_METADATA_KEY: &str = "exoalign.editor.fog";
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FogSettings {
    pub color: [u8; 3],
    pub near: f32,
    pub far: f32,
}
impl Default for FogSettings {
    fn default() -> Self {
        Self {
            color: [255; 3],
            near: 0.,
            far: 5300.,
        }
    }
}
const CAMERA_METADATA_KEY: &str = "exoalign.editor.camera";
pub(crate) const BACKGROUND_METADATA_KEY: &str = "exoalign.background";

pub(crate) fn background(project: &Project) -> Option<[u8; 4]> {
    Deserialize::deserialize(project.metadata.get(BACKGROUND_METADATA_KEY)?).ok()
}
type CameraValues = (f32, f32, bool, f32, f32, f32, bool);
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub type LayerId = String;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    #[default]
    Shape,
    Text,
    Drawing,
    Camera,
    Null,
    Group,
    Media,
}

impl LayerKind {
    pub fn timeline_color(self) -> Color32 {
        match self {
            Self::Shape => Color32::from_rgb(76, 109, 156),
            Self::Text => Color32::from_rgb(140, 110, 199),
            Self::Drawing => Color32::from_rgb(140, 110, 199),
            Self::Camera => Color32::from_rgb(224, 70, 114),
            Self::Null => Color32::from_rgb(100, 116, 139),
            Self::Group => Color32::from_rgb(14, 165, 164),
            Self::Media => Color32::from_rgb(76, 109, 156),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayerStroke {
    pub points: Vec<[f32; 2]>,
    pub color: [u8; 4],
    /// Brush width as a fraction of the composition's shorter edge.
    pub size: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub kind: LayerKind,
    #[serde(default)]
    pub is_group: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) binding: Option<crate::rig::Binding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pivot: Option<crate::rig::Pivot>,
    /// Tilt inherited from a group that was ungrouped. Kept outside local
    /// affine transforms so ungrouping stays visually exact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) baked_tilt: Option<crate::rig::Projective>,
    #[serde(default)]
    pub group_mode: GroupMode,
    #[serde(default)]
    pub children: Vec<Layer>,
    pub visible: bool,
    pub start_sec: f32,
    pub end_sec: f32,
    /// Normalized center position within the composition.
    pub position: [f32; 2],
    pub scale: [f32; 2],
    pub rotation: f32,
    #[serde(default)]
    pub rotation_x: f32,
    #[serde(default)]
    pub rotation_y: f32,
    #[serde(default)]
    pub z: f32,
    #[serde(default)]
    pub skew_x: f32,
    #[serde(default)]
    pub skew_y: f32,
    #[serde(default = "default_aspect_lock")]
    pub aspect_lock: bool,
    #[serde(default)]
    pub transform_keyframes: Vec<TransformKeyframe>,
    #[serde(default)]
    pub transform_easing: BorderShadowEasing,
    pub opacity: f32,
    #[serde(default)]
    pub opacity_keyframes: Vec<OpacityKeyframe>,
    #[serde(default)]
    pub opacity_easing: BorderShadowEasing,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub color_keyframes: Vec<ColorKeyframe>,
    pub color: [u8; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vector: Option<crate::vector::Path>,
    pub shape: String,
    pub text: String,
    #[serde(default)]
    pub text_style: crate::text_tool::Style,
    pub effects: Vec<Effect>,
    pub strokes: Vec<LayerStroke>,
    #[serde(default)]
    pub source: Option<std::sync::Arc<str>>,
    #[serde(default)]
    pub fill_mode: FillMode,
    #[serde(default)]
    pub gradient_type: GradientType,
    #[serde(default = "default_gradient_angle")]
    pub gradient_angle: f32,
    #[serde(default = "default_gradient_stops")]
    pub gradient_stops: [GradientStop; 2],
    #[serde(default)]
    pub active_gradient_stop: usize,
    #[serde(default)]
    pub fill_media_source: Option<std::sync::Arc<str>>,
    #[serde(default)]
    pub fill_media_name: Option<String>,
    #[serde(default)]
    pub fill_media_fit: FillMediaFit,
    #[serde(
        default,
        skip_serializing_if = "crate::media_actions::Display::unchanged"
    )]
    pub(crate) media_display: crate::media_actions::Display,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) custom_font: Option<String>,
    #[serde(default = "default_blend_mode")]
    pub blend_mode: BlendMode,
    #[serde(default = "default_stroke_color")]
    pub stroke_color: [u8; 4],
    #[serde(default)]
    pub stroke_enabled: bool,
    #[serde(default = "default_stroke_width")]
    pub stroke_width: f32,
    #[serde(default)]
    pub stroke_cap: StrokeCap,
    #[serde(default)]
    pub stroke_join: StrokeJoin,
    #[serde(default)]
    pub stroke_start: f32,
    #[serde(default = "default_stroke_end")]
    pub stroke_end: f32,
    #[serde(default)]
    pub border_added: bool,
    #[serde(default = "default_border_enabled")]
    pub border_enabled: bool,
    #[serde(default = "default_border_color")]
    pub border_color: [u8; 4],
    #[serde(default = "default_border_width")]
    pub border_width: f32,
    #[serde(default)]
    pub border_position: BorderPosition,
    #[serde(default)]
    pub border_shadow_keyframes: Vec<BorderShadowKeyframe>,
    #[serde(default)]
    pub border_shadow_easing: BorderShadowEasing,
    #[serde(default)]
    pub shadow_enabled: bool,
    #[serde(default = "default_shadow_color")]
    pub shadow_color: [u8; 4],
    #[serde(default = "default_shadow_size")]
    pub shadow_size: f32,
    #[serde(default = "default_shadow_alpha")]
    pub shadow_alpha: f32,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default)]
    pub speed_keyframes: Vec<ScalarKeyframe>,
    #[serde(default)]
    pub speed_easing: BorderShadowEasing,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default)]
    pub volume_keyframes: Vec<ScalarKeyframe>,
    #[serde(default)]
    pub volume_easing: BorderShadowEasing,
    #[serde(default)]
    pub muted_audio: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayerPreset {
    pub name: String,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupMode {
    #[default]
    Normal,
    Mask,
    Exclude,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FillMode {
    None,
    #[default]
    Solid,
    Gradient,
    Media,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientType {
    #[default]
    Linear,
    Radial,
    Sweep,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    pub position: f32,
    pub color: [u8; 4],
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FillMediaFit {
    #[default]
    Cover,
    Contain,
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokeCap {
    Butt,
    #[default]
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokeJoin {
    #[default]
    Bevel,
    Round,
    Miter,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BorderPosition {
    #[default]
    Inside,
    Center,
    Outside,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BorderShadowEasing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BorderShadowKeyframe {
    pub time_sec: f32,
    pub tab: BorderShadowTab,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BorderShadowTab {
    #[default]
    Stroke,
    Border,
    Shadow,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StrokeTrimTarget {
    #[default]
    None,
    Start,
    End,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerAlignment {
    Left,
    CenterH,
    Right,
    Top,
    CenterV,
    Bottom,
    DistributeH,
    DistributeV,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MultiTimingAction {
    TrimToPlayhead,
    MoveToPlayhead,
    AlignStart,
    Sequence,
    AlignEnd,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TransformSubTab {
    #[default]
    Position,
    Rotation,
    Scale,
    Skew,
}

pub(crate) fn fill_preview_key(layer_id: &str) -> String {
    format!("fill-media:{layer_id}")
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Darken,
    #[serde(alias = "darker_color")]
    DarkerColor,
    #[serde(alias = "color_burn")]
    ColorBurn,
    #[serde(alias = "linear_burn")]
    LinearBurn,
    Screen,
    Lighten,
    #[serde(alias = "lighter_color")]
    LighterColor,
    #[serde(alias = "color_dodge")]
    ColorDodge,
    #[serde(alias = "linear_dodge")]
    LinearDodge,
    Overlay,
    #[serde(alias = "soft_light")]
    SoftLight,
    #[serde(alias = "hard_light")]
    HardLight,
    #[serde(alias = "soft_overlay")]
    SoftOverlay,
    #[serde(alias = "vivid_light")]
    VividLight,
    #[serde(alias = "linear_light")]
    LinearLight,
    #[serde(alias = "pin_light")]
    PinLight,
    Difference,
    Exclusion,
    Subtract,
    Divide,
    Hue,
    Saturation,
    Color,
    Luminance,
    Mask,
    Exclude,
}

impl BlendMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiply => "Multiply",
            Self::Darken => "Darken",
            Self::DarkerColor => "Darker Color",
            Self::ColorBurn => "Color Burn",
            Self::LinearBurn => "Linear Burn",
            Self::Screen => "Screen",
            Self::Lighten => "Lighten",
            Self::LighterColor => "Lighter Color",
            Self::ColorDodge => "Color Dodge",
            Self::LinearDodge => "Linear Dodge",
            Self::Overlay => "Overlay",
            Self::SoftLight => "Soft Light",
            Self::HardLight => "Hard Light",
            Self::SoftOverlay => "Soft Overlay",
            Self::VividLight => "Vivid Light",
            Self::LinearLight => "Linear Light",
            Self::PinLight => "Pin Light",
            Self::Difference => "Difference",
            Self::Exclusion => "Exclusion",
            Self::Subtract => "Subtract",
            Self::Divide => "Divide",
            Self::Hue => "Hue",
            Self::Saturation => "Saturation",
            Self::Color => "Color",
            Self::Luminance => "Luminance",
            Self::Mask => "Mask",
            Self::Exclude => "Exclude",
        }
    }

    pub fn group(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiply
            | Self::Darken
            | Self::DarkerColor
            | Self::ColorBurn
            | Self::LinearBurn => "Darken",
            Self::Screen
            | Self::Lighten
            | Self::LighterColor
            | Self::ColorDodge
            | Self::LinearDodge => "Lighten",
            Self::Overlay
            | Self::SoftLight
            | Self::HardLight
            | Self::SoftOverlay
            | Self::VividLight
            | Self::LinearLight
            | Self::PinLight => "Contrast",
            Self::Difference | Self::Exclusion | Self::Subtract | Self::Divide => "Difference",
            Self::Hue | Self::Saturation | Self::Color | Self::Luminance => "Color",
            Self::Mask | Self::Exclude => "Mask",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpacityKeyframe {
    pub time_sec: f32,
    pub opacity: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<crate::animation::Curve>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorKeyframe {
    pub time_sec: f32,
    pub color: [u8; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<crate::animation::Curve>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransformKeyframe {
    #[serde(default)]
    pub channel: crate::animation::Channel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<crate::animation::Curve>,
    pub time_sec: f32,
    pub shape: String,
    pub position: [f32; 2],
    pub z: f32,
    pub scale: [f32; 2],
    pub rotation: f32,
    #[serde(default)]
    pub rotation_x: f32,
    #[serde(default)]
    pub rotation_y: f32,
    pub skew_x: f32,
    pub skew_y: f32,
    pub aspect_lock: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScalarKeyframe {
    pub time_sec: f32,
    pub value: f32,
}

fn default_aspect_lock() -> bool {
    true
}

fn default_blend_mode() -> BlendMode {
    BlendMode::Normal
}

fn default_gradient_angle() -> f32 {
    135.0
}

fn default_gradient_stops() -> [GradientStop; 2] {
    [
        GradientStop {
            position: 0.0,
            color: [0, 0, 0, 255],
        },
        GradientStop {
            position: 100.0,
            color: [255, 255, 255, 255],
        },
    ]
}

fn default_stroke_color() -> [u8; 4] {
    [238, 242, 248, 255]
}

fn default_stroke_width() -> f32 {
    4.0
}

fn default_stroke_end() -> f32 {
    100.0
}

fn default_border_enabled() -> bool {
    true
}

fn default_border_color() -> [u8; 4] {
    [0, 242, 169, 255]
}

fn default_border_width() -> f32 {
    4.0
}

fn default_shadow_color() -> [u8; 4] {
    [0, 0, 0, 255]
}

fn default_shadow_size() -> f32 {
    4.0
}

fn default_shadow_alpha() -> f32 {
    1.0
}

fn default_speed() -> f32 {
    1.0
}

fn default_volume() -> f32 {
    100.0
}

fn find_layer<'a>(layers: &'a [Layer], id: &str) -> Option<&'a Layer> {
    for layer in layers {
        if layer.id == id {
            return Some(layer);
        }
        if let Some(found) = find_layer(&layer.children, id) {
            return Some(found);
        }
    }
    None
}

fn find_layer_mut<'a>(layers: &'a mut [Layer], id: &str) -> Option<&'a mut Layer> {
    for layer in layers {
        if layer.id == id {
            return Some(layer);
        }
        if let Some(found) = find_layer_mut(&mut layer.children, id) {
            return Some(found);
        }
    }
    None
}

pub(crate) fn collect_layers<'a>(layers: &'a [Layer], collected: &mut Vec<&'a Layer>) {
    for layer in layers {
        collected.push(layer);
        collect_layers(&layer.children, collected);
    }
}

fn normalized_layer_bounds(layer: &Layer) -> [f32; 4] {
    if layer.is_group && !layer.children.is_empty() {
        let mut bounds = layer.children.iter().map(normalized_layer_bounds);
        if let Some(first) = bounds.next() {
            return bounds.fold(first, |bounds, child| {
                [
                    bounds[0].min(child[0]),
                    bounds[1].min(child[1]),
                    bounds[2].max(child[2]),
                    bounds[3].max(child[3]),
                ]
            });
        }
    }
    let depth_scale = (1.0 + layer.z / 10_800.0).clamp(0.1, 2.0);
    let width = layer.scale[0].abs() * depth_scale;
    let height = layer.scale[1].abs() * depth_scale;
    let (sin, cos) = layer.rotation.to_radians().sin_cos();
    let half_width = (width * cos.abs() + height * sin.abs()) * 0.5;
    let half_height = (width * sin.abs() + height * cos.abs()) * 0.5;
    [
        layer.position[0] - half_width,
        layer.position[1] - half_height,
        layer.position[0] + half_width,
        layer.position[1] + half_height,
    ]
}

// Child geometry and animation keys use composition coordinates. Apply a
// group's change once to each descendant so ungrouping preserves the scene.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Pose {
    center: [f32; 2],
    scale: [f32; 2],
    rotation: f32,
    rotation_x: f32,
    rotation_y: f32,
    skew: [f32; 2],
}

impl Layer {
    pub(crate) fn pose(&self) -> Pose {
        let depth = (1. + self.z / 10800.).clamp(0.1, 2.);
        Pose {
            center: self.position,
            scale: self.scale.map(|n| n.abs().max(0.0001) * depth),
            rotation: self.rotation,
            rotation_x: self.rotation_x,
            rotation_y: self.rotation_y,
            skew: [self.skew_x, self.skew_y],
        }
    }

    fn fit_group(&mut self) {
        if !self.is_group || self.children.is_empty() || !self.transform_keyframes.is_empty() {
            return;
        }
        let [x0, y0, x1, y1] = normalized_layer_bounds(self);
        self.position = [(x0 + x1) * 0.5, (y0 + y1) * 0.5];
        self.scale = [(x1 - x0).max(0.001), (y1 - y0).max(0.001)];
        self.rotation = 0.;
        // Keep 3D tilt: it is evaluated by the rig on descendants and is not
        // baked into children by transform_contents, so resetting would make
        // the tilt disappear when leaving group editing.
        self.z = 0.;
        self.skew_x = 0.;
        self.skew_y = 0.;
    }

    pub(crate) fn transform_contents(&mut self, old: Pose, aspect: f32) {
        let new = self.pose();
        if old == new || (self.children.is_empty() && self.strokes.is_empty()) {
            return;
        }
        let ratio = [new.scale[0] / old.scale[0], new.scale[1] / old.scale[1]];
        let angle = new.rotation - old.rotation;
        let skew = [new.skew[0] - old.skew[0], new.skew[1] - old.skew[1]];
        let (s, c) = old.rotation.to_radians().sin_cos();
        let (sn, cn) = new.rotation.to_radians().sin_cos();
        let [kx, ky] = skew.map(|n| n.clamp(-75., 75.).to_radians().tan());
        let map = |pt: &mut [f32; 2]| {
            let x = (pt[0] - old.center[0]) * aspect;
            let y = pt[1] - old.center[1];
            let u = (c * x + s * y) * ratio[0];
            let v = (-s * x + c * y) * ratio[1];
            let dx = cn * u - sn * v;
            let dy = sn * u + cn * v;
            *pt = [
                new.center[0] + (dx + kx * dy) / aspect,
                new.center[1] + dy + ky * dx,
            ];
        };
        let scale = |size: &mut [f32; 2]| {
            size[0] *= ratio[0];
            size[1] *= ratio[1];
        };
        // A controller already moves all of its linked children. Baking
        // the same change into their local poses and keys would double it.
        let controllers = crate::rig::group_controllers(&self.children);
        let mut pending = vec![self];
        let mut root = true;
        while let Some(layer) = pending.pop() {
            if !root {
                if layer.inherits_from(&controllers) {
                    continue;
                }
                map(&mut layer.position);
                scale(&mut layer.scale);
                layer.rotation += angle;
                layer.skew_x += skew[0];
                layer.skew_y += skew[1];
                for key in &mut layer.transform_keyframes {
                    map(&mut key.position);
                    scale(&mut key.scale);
                    key.rotation += angle;
                    key.skew_x += skew[0];
                    key.skew_y += skew[1];
                }
            }
            root = false;
            for stroke in &mut layer.strokes {
                for point in &mut stroke.points {
                    map(point);
                }
                stroke.size *= (ratio[0] * ratio[1]).sqrt();
            }
            pending.extend(&mut layer.children);
        }
    }

    pub(crate) fn shift_time(&mut self, delta: f32) {
        self.visit_times(&mut |time| *time += delta);
    }

    fn visit_times(&mut self, visit: &mut impl FnMut(&mut f32)) {
        visit(&mut self.start_sec);
        visit(&mut self.end_sec);
        for frame in &mut self.transform_keyframes {
            visit(&mut frame.time_sec);
        }
        if let Some(v) = &mut self.vector {
            for key in &mut v.keys {
                visit(&mut key.time_sec);
            }
        }
        for frame in &mut self.color_keyframes {
            visit(&mut frame.time_sec);
        }
        for frame in &mut self.opacity_keyframes {
            visit(&mut frame.time_sec);
        }
        for frame in &mut self.border_shadow_keyframes {
            visit(&mut frame.time_sec);
        }
        for frame in self
            .speed_keyframes
            .iter_mut()
            .chain(&mut self.volume_keyframes)
        {
            visit(&mut frame.time_sec);
        }
        for child in &mut self.children {
            child.visit_times(visit);
        }
    }
}

pub(crate) fn translate_layer(layer: &mut Layer, delta: [f32; 2]) {
    let old = layer.pose();
    layer.position[0] += delta[0];
    layer.position[1] += delta[1];
    for key in &mut layer.transform_keyframes {
        key.position[0] += delta[0];
        key.position[1] += delta[1];
    }
    // Translation alone is independent of the canvas aspect ratio.
    layer.transform_contents(old, 1.);
}

pub fn find_list_by_path<'a>(layers: &'a [Layer], path: &[String]) -> Option<&'a [Layer]> {
    let mut scope = layers;
    for id in path {
        scope = &scope.iter().find(|l| l.id == *id && l.is_group)?.children;
    }
    Some(scope)
}

fn find_list_by_path_mut<'a>(
    mut layers: &'a mut Vec<Layer>,
    path: &[String],
) -> &'a mut Vec<Layer> {
    for id in path {
        let Some(index) = layers.iter().position(|l| l.id == *id && l.is_group) else {
            break;
        };
        layers = &mut layers[index].children;
    }
    layers
}

fn remove_layers_recursive(layers: &mut Vec<Layer>, ids: &std::collections::HashSet<String>) {
    layers.retain_mut(|layer| {
        remove_layers_recursive(&mut layer.children, ids);
        !ids.contains(&layer.id)
    });
}

fn regenerate_layer_ids(layer: &mut Layer, mapping: &mut Vec<(LayerId, LayerId)>) {
    let previous_id = layer.id.clone();
    layer.id = unique_id(if layer.is_group { "group" } else { "layer" });
    mapping.push((previous_id, layer.id.clone()));
    for effect in &mut layer.effects {
        effect.id = unique_id("effect");
    }
    for child in &mut layer.children {
        regenerate_layer_ids(child, mapping);
    }
}

impl BorderShadowEasing {
    pub fn sample(self, t: f32) -> f32 {
        match self {
            BorderShadowEasing::Linear => t,
            BorderShadowEasing::EaseIn => t * t,
            BorderShadowEasing::EaseOut => 1.0 - (1.0 - t).powi(2),
            BorderShadowEasing::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) * 0.5
                }
            }
        }
    }
}
pub(crate) fn sample_pair<T>(
    keys: &[T],
    time: f32,
    at: impl Fn(&T) -> f32,
    ease: BorderShadowEasing,
) -> Option<(&T, &T, f32)> {
    let mut before = None;
    let mut after = None;
    for key in keys {
        let t = at(key);
        if t <= time && before.is_none_or(|prev| at(prev) < t) {
            before = Some(key);
        }
        if t >= time && after.is_none_or(|next| at(next) > t) {
            after = Some(key);
        }
    }
    let a = before.or(after)?;
    let b = after.unwrap_or(a);
    let t = if at(b) > at(a) {
        (time - at(a)) / (at(b) - at(a))
    } else {
        0.0
    };
    Some((a, b, ease.sample(t)))
}

impl Layer {
    fn sample(&mut self, time: f32, aspect: f32) {
        if self.children.is_empty()
            && self.vector.is_none()
            && self.transform_keyframes.is_empty()
            && self.opacity_keyframes.is_empty()
            && self.color_keyframes.is_empty()
            && self.speed_keyframes.is_empty()
            && self.volume_keyframes.is_empty()
        {
            return;
        }
        let old = self.pose();
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        self.sample_transform(time);
        if let Some(v) = &mut self.vector {
            v.sample(time);
        }
        if let Some((a, b, t)) = sample_pair(
            &self.opacity_keyframes,
            time,
            |k| k.time_sec,
            BorderShadowEasing::Linear,
        ) {
            let t = a
                .curve
                .unwrap_or(crate::animation::Curve::Preset(self.opacity_easing))
                .sample(t);
            self.opacity = lerp(a.opacity, b.opacity, t);
        }
        if let Some((a, b, t)) = sample_pair(
            &self.color_keyframes,
            time,
            |k| k.time_sec,
            BorderShadowEasing::Linear,
        ) {
            let t = a.curve.map_or(t, |curve| curve.sample(t));
            self.color = std::array::from_fn(|i| {
                lerp(f32::from(a.color[i]), f32::from(b.color[i]), t).round() as u8
            });
        }
        if let Some((a, b, t)) = sample_pair(
            &self.speed_keyframes,
            time,
            |k| k.time_sec,
            self.speed_easing,
        ) {
            self.speed = lerp(a.value, b.value, t);
        }
        if let Some((a, b, t)) = sample_pair(
            &self.volume_keyframes,
            time,
            |k| k.time_sec,
            self.volume_easing,
        ) {
            self.volume = lerp(a.value, b.value, t);
        }
        self.transform_contents(old, aspect);
        for child in &mut self.children {
            child.sample(time, aspect);
        }
    }

    pub fn new(
        name: String,
        kind: LayerKind,
        shape: impl Into<String>,
        color: Color32,
        playhead: f32,
        duration: f32,
    ) -> Self {
        Self {
            id: unique_id("layer"),
            name,
            kind,
            is_group: kind == LayerKind::Group,
            binding: None,
            pivot: None,
            baked_tilt: None,
            group_mode: GroupMode::Normal,
            children: Vec::new(),
            visible: true,
            start_sec: if kind == LayerKind::Null {
                0.
            } else {
                playhead
            },
            end_sec: if kind == LayerKind::Null {
                duration
            } else {
                duration.max(playhead + 1.0)
            },
            position: [0.5, 0.5],
            scale: if kind == LayerKind::Null {
                [1., 1.]
            } else {
                [0.32, 0.32]
            },
            rotation: 0.0,
            rotation_x: 0.0,
            rotation_y: 0.0,
            z: 0.0,
            skew_x: 0.0,
            skew_y: 0.0,
            aspect_lock: default_aspect_lock(),
            transform_keyframes: Vec::new(),
            transform_easing: BorderShadowEasing::Linear,
            opacity: 1.0,
            opacity_keyframes: Vec::new(),
            color_keyframes: Vec::new(),
            opacity_easing: BorderShadowEasing::Linear,
            color: [color.r(), color.g(), color.b(), color.a()],
            vector: None,
            shape: shape.into(),
            text: "Text".to_owned(),
            text_style: Default::default(),
            effects: Vec::new(),
            strokes: Vec::new(),
            source: None,
            fill_mode: FillMode::Solid,
            gradient_type: GradientType::Linear,
            gradient_angle: default_gradient_angle(),
            gradient_stops: default_gradient_stops(),
            active_gradient_stop: 0,
            fill_media_source: None,
            fill_media_name: None,
            fill_media_fit: FillMediaFit::Cover,
            media_display: Default::default(),
            custom_font: None,
            blend_mode: BlendMode::Normal,
            stroke_color: [238, 242, 248, 255],
            stroke_enabled: false,
            stroke_width: 4.0,
            stroke_cap: StrokeCap::Round,
            stroke_join: StrokeJoin::Bevel,
            stroke_start: 0.0,
            stroke_end: 100.0,
            border_added: false,
            border_enabled: true,
            border_color: default_border_color(),
            border_width: 4.0,
            border_position: BorderPosition::Inside,
            border_shadow_keyframes: Vec::new(),
            border_shadow_easing: BorderShadowEasing::Linear,
            shadow_enabled: false,
            shadow_color: [0, 0, 0, 255],
            shadow_size: 4.0,
            shadow_alpha: 1.0,
            speed: 1.0,
            speed_keyframes: Vec::new(),
            speed_easing: BorderShadowEasing::Linear,
            volume: 100.0,
            volume_keyframes: Vec::new(),
            volume_easing: BorderShadowEasing::Linear,
            muted_audio: false,
        }
    }

    pub fn color32(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(
            self.color[0],
            self.color[1],
            self.color[2],
            (f32::from(self.color[3]) * self.opacity.clamp(0.0, 1.0)).round() as u8,
        )
    }
}

#[derive(Clone)]
pub struct EditorSnapshot {
    dimensions: [u32; 2],
    frame_rate: exoalight_shared::project::FrameRate,
    background: Option<[u8; 4]>,
    duration_sec: f32,
    camera: CameraValues,
    fog_settings: FogSettings,
    pub layers: Vec<Layer>,
    pub selected_layer: Option<LayerId>,
    pub selected_ids: Vec<LayerId>,
    pub group_path: Vec<LayerId>,
    pub multi_select_mode: bool,
    pub ms_align_open: bool,
    pub inspector_open: bool,
    pub tab: InspectorTab,
    pub media: Vec<MediaRef>,
    pub tracks: Vec<Track>,
    pub image_previews: HashMap<String, (eframe::egui::TextureHandle, [u32; 2])>,
    pub markers: Vec<f32>,
    pub layer_presets: Vec<LayerPreset>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ViewportGestureKind {
    Move,
    Resize { x_direction: i8, y_direction: i8 },
    Rotate,
}

#[derive(Clone, Debug)]
pub struct ViewportDrag {
    pub layer_id: LayerId,
    pub kind: ViewportGestureKind,
    pub pointer_start: [f32; 2],
    pub position_start: [f32; 2],
    pub scale_start: [f32; 2],
    pub rotation_start: f32,
    pub pointer_angle_start: f32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InspectorTab {
    #[default]
    LayerActions,
    ColorFill,
    BorderShadow,
    Blending,
    EditShape,
    Speed,
    Audio,
    Presets,
    Effects,
    Camera,
    Transform,
    Drawing,
    Browser,
    Info,
    Add,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AddSubTab {
    #[default]
    Shape,
    Object,
    Audio,
    Media,
    Template,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DrawTool {
    #[default]
    Pencil,
    Brush,
    Smudge,
    Eraser,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectPage {
    #[default]
    Home,
    Projects,
    Templates,
    Tutorials,
    Editor,
}

#[derive(Clone, Copy)]
pub(crate) struct SelectionSweep {
    pub last: usize,
    pub select: bool,
}

pub struct EditorState {
    pub project: Project,
    pub project_path: Option<PathBuf>,
    pub layers: Vec<Layer>,
    pub image_previews: HashMap<String, (eframe::egui::TextureHandle, [u32; 2])>,
    pub markers: Vec<f32>,
    pub selected_layer: Option<LayerId>,
    pub selected_ids: Vec<LayerId>,
    pub multi_select_mode: bool,
    pub ms_align_open: bool,
    pub last_tap: Option<(LayerId, f64)>,
    pub group_path: Vec<LayerId>,
    pub clipboard: Vec<Layer>,
    pub layer_presets: Vec<LayerPreset>,
    pub text_ui: crate::text_tool::Tools,
    pub(crate) font_picker: crate::fonts::Picker,
    pub vector_edit: crate::vector::Edit,
    pub viewport_drag: Option<ViewportDrag>,
    pub undo_stack: Vec<EditorSnapshot>,
    pub redo_stack: Vec<EditorSnapshot>,
    pub(crate) timeline_drag_start: Option<timing::ClipDrag>,
    pub(crate) snap_pixels: f32,
    pub(crate) snapping: bool,
    pub(crate) timeline_sweep: Option<SelectionSweep>,
    pub timeline_reorder_drag: Option<String>,
    pub timeline_reorder_target: Option<usize>,
    pub inspector_drag_recorded: bool,
    pub effect_drag: Option<usize>,
    pub sample_color: bool,
    pub fog: bool,
    pub fog_settings: FogSettings,
    pub group_rename_active: bool,
    pub effect_catalog: Option<&'static EffectCatalog>,
    pub effect_ui: crate::inspector::effect_panel::Selection,
    pub effect_detail: Option<String>,
    pub effect_guide: bool,
    pub preview_quality: f32,
    pub motion_blur_samples: u8,
    pub timeline_zoom: f32,
    pub effect_favorites_only: bool,
    pub effect_search: String,
    pub effect_browser_category: Option<String>,
    pub expanded_effect: Option<String>,
    pub playhead_sec: f32,
    /// Visual offset only. Never used to sample layers or write a project.
    pub(crate) timeline_offset_sec: f32,
    pub duration_sec: f32,
    pub playing: bool,
    pub looping: bool,
    pub show_grid: bool,
    pub camera_view: bool,
    pub zoom_pct: u16,
    pub inspector_open: bool,
    pub tab: InspectorTab,
    pub add_tab: AddSubTab,
    pub blending_open_group: Option<String>,
    pub blending_curve_open: bool,
    pub color_curve_open: bool,
    pub stage_tools: bool,
    pub camera_hint_until: Option<f64>,
    pub border_shadow_tab: BorderShadowTab,
    pub border_shadow_curve_open: bool,
    pub transform_channel: crate::animation::Channel,
    pub curve_clipboard: Option<crate::animation::Curve>,
    pub transform_subtab: TransformSubTab,
    /// Selected 3D rotation axis in the inspector: 0 = X, 1 = Y, 2 = Z.
    pub rotation_axis: u8,
    pub transform_curve_open: bool,
    pub key_selection: Option<crate::key_editor::KeySelection>,
    pub shape_curve_open: bool,
    pub speed_curve_open: bool,
    pub audio_curve_open: bool,
    pub stroke_trim_target: StrokeTrimTarget,
    pub draw_tool: DrawTool,
    pub brush_size: f32,
    pub brush_color: Color32,
    pub fov: f32,
    pub camera_distance: f32,
    pub focus_blur: bool,
    pub focus_distance: f32,
    pub depth_of_field: f32,
    pub blur_strength: f32,
    pub status: Option<String>,
    pub dirty: bool,
    pub(crate) media_browser: crate::media::Browser,
    pub(crate) save_element: bool,
    damaged_layers: bool,
}

impl EditorState {
    pub fn new(project: Project, project_path: Option<PathBuf>) -> Self {
        let duration_sec = seconds_for_project(&project);
        let duration_sec = if duration_sec > 0.0 && duration_sec.is_finite() {
            duration_sec
        } else {
            16.0
        };
        let fog_settings = project
            .metadata
            .get(FOG_METADATA_KEY)
            .and_then(|v| serde_json::from_value::<FogSettings>(v.clone()).ok())
            .filter(|f| f.near >= 0. && f.far >= f.near + 1. && f.far <= 10000.)
            .unwrap_or_default();
        let (fov, camera_distance, focus_blur, focus_distance, depth_of_field, blur_strength, fog) =
            project
                .metadata
                .get(CAMERA_METADATA_KEY)
                .and_then(|v| serde_json::from_value::<CameraValues>(v.clone()).ok())
                .unwrap_or((60.0, 935.0, true, 935.0, 94.0, 2.0, false));
        let frame_rate = project.frame_rate;
        let fps = frame_rate.numerator.max(1) as f32 / frame_rate.denominator.max(1) as f32;
        let playhead_sec = project
            .metadata
            .get(PLAYHEAD_METADATA_KEY)
            .and_then(serde_json::Value::as_u64)
            .map(|frame| frame as f32 / fps)
            .filter(|seconds| seconds.is_finite() && *seconds <= duration_sec)
            .unwrap_or(0.0);
        let (layers, mut metadata_warning) = match project.metadata.get(LAYERS_METADATA_KEY) {
            Some(value) => match Vec::<Layer>::deserialize(value) {
                Ok(layers) => (layers, None),
                Err(error) => (
                    layers_from_project_tracks(&project),
                    Some(format!("Editor layer metadata is invalid: {error}")),
                ),
            },
            None => (layers_from_project_tracks(&project), None),
        };
        let damaged_layers = metadata_warning.is_some();
        let markers = match project.metadata.get(MARKERS_METADATA_KEY) {
            Some(value) => match Vec::<f32>::deserialize(value) {
                Ok(markers) => markers,
                Err(error) => {
                    metadata_warning.get_or_insert_with(|| {
                        format!("Editor marker metadata is invalid: {error}")
                    });
                    Vec::new()
                }
            },
            None => Vec::new(),
        }
        .into_iter()
        .filter(|marker| marker.is_finite() && *marker >= 0.0 && *marker <= duration_sec)
        .collect();
        let layer_presets = match project.metadata.get(LAYER_PRESETS_METADATA_KEY) {
            Some(value) => match Vec::<LayerPreset>::deserialize(value) {
                Ok(presets) => presets,
                Err(error) => {
                    metadata_warning.get_or_insert_with(|| {
                        format!("Layer preset metadata is invalid: {error}")
                    });
                    Vec::new()
                }
            },
            None => Vec::new(),
        };
        let effect_catalog = match bundled_catalog() {
            Ok(catalog) => {
                if !catalog.errors.is_empty() {
                    metadata_warning.get_or_insert_with(|| {
                        format!(
                            "Some effects could not be loaded: {}",
                            catalog.errors.join("; ")
                        )
                    });
                }
                Some(catalog)
            }
            Err(error) => {
                metadata_warning
                    .get_or_insert_with(|| format!("Effect catalog unavailable: {error}"));
                None
            }
        };
        let motion_blur_samples = motion_blur_samples_from_metadata(&project.metadata);
        Self {
            project,
            project_path,
            layers,
            image_previews: HashMap::new(),
            markers,
            selected_layer: None,
            selected_ids: Vec::new(),
            multi_select_mode: false,
            ms_align_open: false,
            last_tap: None,
            group_path: Vec::new(),
            clipboard: Vec::new(),
            layer_presets,
            text_ui: Default::default(),
            font_picker: Default::default(),
            vector_edit: Default::default(),
            viewport_drag: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            timeline_drag_start: None,
            snap_pixels: 5.,
            snapping: false,
            timeline_sweep: None,
            timeline_reorder_drag: None,
            timeline_reorder_target: None,
            inspector_drag_recorded: false,
            effect_drag: None,
            sample_color: false,
            fog,
            fog_settings,
            group_rename_active: false,
            effect_catalog,
            effect_ui: Default::default(),
            effect_detail: None,
            effect_guide: false,
            preview_quality: -1.0,
            motion_blur_samples,
            timeline_zoom: 1.0,
            effect_favorites_only: false,
            effect_search: String::new(),
            effect_browser_category: None,
            expanded_effect: None,
            playhead_sec,
            timeline_offset_sec: 0.,
            duration_sec,
            playing: false,
            looping: true,
            show_grid: true,
            camera_view: false,
            zoom_pct: 100,
            inspector_open: false,
            tab: InspectorTab::LayerActions,
            add_tab: AddSubTab::Shape,
            blending_open_group: None,
            blending_curve_open: false,
            color_curve_open: false,
            stage_tools: false,
            camera_hint_until: None,
            border_shadow_tab: BorderShadowTab::Stroke,
            border_shadow_curve_open: false,
            transform_channel: Default::default(),
            curve_clipboard: None,
            transform_subtab: TransformSubTab::Position,
            rotation_axis: 2,
            transform_curve_open: false,
            key_selection: None,
            shape_curve_open: false,
            speed_curve_open: false,
            audio_curve_open: false,
            stroke_trim_target: StrokeTrimTarget::None,
            draw_tool: DrawTool::Pencil,
            brush_size: 5.0,
            brush_color: Color32::BLUE,
            fov,
            camera_distance,
            focus_blur,
            focus_distance,
            depth_of_field,
            blur_strength,
            status: metadata_warning,
            dirty: false,
            media_browser: Default::default(),
            save_element: false,
            damaged_layers,
        }
    }

    /// Update one small standalone layer in both the saved and sampled views.
    /// Any structural change or media replacement needs the full snapshot.
    pub(crate) fn apply_shared_layer(&mut self, raw: serde_json::Value) -> bool {
        let Ok(mut layer) = Layer::deserialize(&raw) else {
            return false;
        };
        let Some(i) = self.layers.iter().position(|l| l.id == layer.id) else {
            return false;
        };
        let old = &self.layers[i];
        if layer.kind != old.kind
            || old.source.is_some()
            || old.fill_media_source.is_some()
            || !old.children.is_empty()
            || layer.source.is_some()
            || layer.fill_media_source.is_some()
            || !layer.children.is_empty()
        {
            return false;
        }
        let Some(slot) = self
            .project
            .metadata
            .get_mut(LAYERS_METADATA_KEY)
            .and_then(|v| v.get_mut(i))
            .filter(|v| v["id"] == layer.id)
        else {
            return false;
        };
        *slot = raw;
        layer.sample(
            self.playhead_sec,
            self.project.width.max(1) as f32 / self.project.height.max(1) as f32,
        );
        self.layers[i] = layer;
        self.key_selection = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        true
    }

    /// Replace saved content without resetting the user's view or decoding
    /// unchanged images. Remote snapshots do not accumulate in Undo.
    pub(crate) fn apply_shared(&mut self, project: Project) {
        debug_assert_eq!(self.project.id, project.id);
        // Older projects omit the default frame. Persisting frame zero on
        // the first effects edit is not a request to rewind the local preview.
        let frame = |p: &Project| {
            p.metadata
                .get(PLAYHEAD_METADATA_KEY)
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0)
        };
        let moved = frame(&project) != frame(&self.project);
        let mut next = Self::new(project, None);
        {
            next.project_path = self.project_path.take();
        }
        next.zoom_pct = self.zoom_pct;
        next.show_grid = self.show_grid;
        next.stage_tools = self.stage_tools;
        next.camera_view = self.camera_view;
        next.playing = self.playing;
        next.looping = self.looping;
        next.clipboard = std::mem::take(&mut self.clipboard);
        next.media_browser = std::mem::take(&mut self.media_browser);
        next.curve_clipboard = self.curve_clipboard.take();
        next.set_group_path(self.group_path.clone());
        if self.selected_ids.is_empty() || next.select_siblings(self.selected_ids.clone()).is_ok() {
            next.inspector_open = self.inspector_open;
            next.tab = self.tab;
            next.add_tab = self.add_tab;
            next.transform_subtab = self.transform_subtab;
            next.transform_channel = self.transform_channel;
            next.rotation_axis = self.rotation_axis;
            next.effect_detail = self.effect_detail.take();
            next.effect_search = std::mem::take(&mut self.effect_search);
            next.effect_browser_category = self.effect_browser_category.take();
            next.effect_favorites_only = self.effect_favorites_only;
            next.expanded_effect = self.expanded_effect.take().filter(|id| {
                next.selected()
                    .is_some_and(|l| l.effects.iter().any(|e| e.id == *id))
            });
        }
        let mut old = Vec::new();
        let mut new = Vec::new();
        collect_layers(&self.layers, &mut old);
        collect_layers(&next.layers, &mut new);
        let old: HashMap<_, _> = old.into_iter().map(|l| (l.id.as_str(), l)).collect();
        for layer in new {
            let Some(prev) = old.get(layer.id.as_str()) else {
                continue;
            };
            if layer.source.is_some() && layer.source == prev.source {
                if let Some(texture) = self.image_previews.remove(&layer.id) {
                    next.image_previews.insert(layer.id.clone(), texture);
                }
            }
            if layer.fill_media_source.is_some()
                && layer.fill_media_source == prev.fill_media_source
            {
                let key = fill_preview_key(&layer.id);
                if let Some(texture) = self.image_previews.remove(&key) {
                    next.image_previews.insert(key, texture);
                }
            }
        }
        next.image_previews.extend(
            self.image_previews
                .drain()
                .filter(|(k, _)| k.starts_with("builtin:")),
        );
        next.seek(if moved {
            next.playhead_sec
        } else {
            self.playhead_sec
        });
        *self = next;
    }

    pub fn snapshot(&self) -> EditorSnapshot {
        EditorSnapshot {
            dimensions: [self.project.width, self.project.height],
            frame_rate: self.project.frame_rate,
            background: background(&self.project),
            duration_sec: self.duration_sec,
            fog_settings: self.fog_settings,
            camera: (
                self.fov,
                self.camera_distance,
                self.focus_blur,
                self.focus_distance,
                self.depth_of_field,
                self.blur_strength,
                self.fog,
            ),
            layers: self.layers.clone(),
            selected_layer: self.selected_layer.clone(),
            selected_ids: self.selected_ids.clone(),
            group_path: self.group_path.clone(),
            multi_select_mode: self.multi_select_mode,
            ms_align_open: self.ms_align_open,
            inspector_open: self.inspector_open,
            tab: self.tab,
            media: self.project.media.clone(),
            tracks: self.project.tracks.clone(),
            image_previews: self.image_previews.clone(),
            markers: self.markers.clone(),
            layer_presets: self.layer_presets.clone(),
        }
    }

    pub fn record_history(&mut self) {
        self.record_snapshot(self.snapshot());
    }

    pub fn record_snapshot(&mut self, snapshot: EditorSnapshot) {
        if self.undo_stack.len() >= 40 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snapshot);
        self.redo_stack.clear();
    }

    fn restore_composition(&mut self, snapshot: &EditorSnapshot) {
        [self.project.width, self.project.height] = snapshot.dimensions;
        self.project.frame_rate = snapshot.frame_rate;
        self.duration_sec = snapshot.duration_sec;
        self.project.duration_frames = (self.duration_sec * self.fps()).round().max(1.) as u64;
        if let Some(rgba) = snapshot.background {
            self.project
                .metadata
                .insert(BACKGROUND_METADATA_KEY.into(), serde_json::json!(rgba));
        } else {
            self.project.metadata.remove(BACKGROUND_METADATA_KEY);
        }
    }

    pub fn undo(&mut self) {
        if self.timeline_drag_start.is_some() {
            self.finish_clip_drag(true);
            return;
        }
        let Some(snapshot) = self.undo_stack.pop() else {
            self.status = Some("Nothing to undo".into());
            return;
        };
        self.redo_stack.push(self.snapshot());
        (
            self.fov,
            self.camera_distance,
            self.focus_blur,
            self.focus_distance,
            self.depth_of_field,
            self.blur_strength,
            self.fog,
        ) = snapshot.camera;
        self.restore_composition(&snapshot);
        self.playhead_sec = self.playhead_sec.min(self.duration_sec);
        self.fog_settings = snapshot.fog_settings;
        self.viewport_drag = None;
        self.timeline_drag_start = None;
        self.timeline_sweep = None;
        self.timeline_reorder_target = None;
        self.timeline_reorder_drag = None;
        self.effect_drag = None;
        self.key_selection = None;
        self.vector_edit = Default::default();
        self.layers = snapshot.layers;
        self.selected_layer = snapshot.selected_layer;
        self.selected_ids = snapshot.selected_ids;
        self.group_path = snapshot.group_path;
        if find_list_by_path(&self.layers, &self.group_path).is_none() {
            self.group_path.clear();
        }
        self.multi_select_mode = snapshot.multi_select_mode;
        self.ms_align_open = snapshot.ms_align_open;
        self.normalize_editor_scope();
        self.inspector_open = snapshot.inspector_open;
        self.tab = snapshot.tab;
        self.project.media = snapshot.media;
        self.project.tracks = snapshot.tracks;
        self.image_previews = snapshot.image_previews;
        self.markers = snapshot.markers;
        self.layer_presets = snapshot.layer_presets;
        self.dirty = true;
        self.seek(self.playhead_sec);
        self.status = Some("Undo".into());
    }

    pub fn redo(&mut self) {
        if self.timeline_drag_start.is_some() {
            self.finish_clip_drag(true);
            return;
        }
        let Some(snapshot) = self.redo_stack.pop() else {
            self.status = Some("Nothing to redo".into());
            return;
        };
        self.undo_stack.push(self.snapshot());
        (
            self.fov,
            self.camera_distance,
            self.focus_blur,
            self.focus_distance,
            self.depth_of_field,
            self.blur_strength,
            self.fog,
        ) = snapshot.camera;
        self.restore_composition(&snapshot);
        self.playhead_sec = self.playhead_sec.min(self.duration_sec);
        self.fog_settings = snapshot.fog_settings;
        self.viewport_drag = None;
        self.timeline_drag_start = None;
        self.timeline_sweep = None;
        self.timeline_reorder_target = None;
        self.timeline_reorder_drag = None;
        self.effect_drag = None;
        self.key_selection = None;
        self.vector_edit = Default::default();
        self.layers = snapshot.layers;
        self.selected_layer = snapshot.selected_layer;
        self.selected_ids = snapshot.selected_ids;
        self.group_path = snapshot.group_path;
        if find_list_by_path(&self.layers, &self.group_path).is_none() {
            self.group_path.clear();
        }
        self.multi_select_mode = snapshot.multi_select_mode;
        self.ms_align_open = snapshot.ms_align_open;
        self.normalize_editor_scope();
        self.inspector_open = snapshot.inspector_open;
        self.tab = snapshot.tab;
        self.project.media = snapshot.media;
        self.project.tracks = snapshot.tracks;
        self.image_previews = snapshot.image_previews;
        self.markers = snapshot.markers;
        self.layer_presets = snapshot.layer_presets;
        self.dirty = true;
        self.seek(self.playhead_sec);
        self.status = Some("Redo".into());
    }

    // Capture a pre-edit tree only on input, once for a continuous drag.
    pub fn edit_snapshot(&self, ui: &eframe::egui::Ui) -> Option<EditorSnapshot> {
        (!self.inspector_drag_recorded
            && ui.input(|i| {
                i.pointer.any_released()
                    || (i.pointer.any_down()
                        && i.pointer
                            .press_origin()
                            .is_some_and(|pos| ui.clip_rect().contains(pos)))
                    || i.events.iter().any(|e| {
                        matches!(
                            e,
                            eframe::egui::Event::Key { pressed: true, .. }
                                | eframe::egui::Event::Paste(_)
                                | eframe::egui::Event::Text(_)
                        )
                    })
            }))
        .then(|| self.snapshot())
    }

    pub fn record_edit(&mut self, ui: &eframe::egui::Ui, before: Option<EditorSnapshot>) {
        if let Some(snapshot) = before {
            self.record_snapshot(snapshot);
            self.inspector_drag_recorded = ui.input(|i| i.pointer.any_down());
        }
        self.dirty = true;
    }

    pub(crate) fn holding_track(&self) -> bool {
        self.timeline_reorder_drag.is_some() || self.timeline_sweep.is_some()
    }

    pub fn is_multi(&self) -> bool {
        self.multi_select_mode || self.selected_ids.len() > 1
    }

    pub fn pick_layer(&mut self, id: &str, modifiers: eframe::egui::Modifiers) {
        if modifiers.shift {
            let ids: Vec<_> = self.active_layers().iter().map(|l| l.id.clone()).collect();
            self.select_layer_range(&ids, id);
        } else if modifiers.ctrl || modifiers.command || self.is_multi() {
            self.toggle_multi_selection(id);
        } else {
            self.select_layer(Some(id.to_owned()));
        }
        if !self.is_multi() {
            self.ms_align_open = false;
        }
    }

    pub fn selected(&self) -> Option<&Layer> {
        self.selected_layer
            .as_deref()
            .and_then(|id| find_layer(&self.layers, id))
    }

    pub fn selected_mut(&mut self) -> Option<&mut Layer> {
        let id = self.selected_layer.as_deref()?;
        find_layer_mut(&mut self.layers, id)
    }

    pub fn active_layers(&self) -> &[Layer] {
        find_list_by_path(&self.layers, &self.group_path).unwrap_or(&self.layers)
    }

    pub fn active_layers_mut(&mut self) -> &mut Vec<Layer> {
        if find_list_by_path(&self.layers, &self.group_path).is_none() {
            self.group_path.clear();
            return &mut self.layers;
        }
        find_list_by_path_mut(&mut self.layers, &self.group_path)
    }

    fn normalize_editor_scope(&mut self) {
        if find_list_by_path(&self.layers, &self.group_path).is_none() {
            self.group_path.clear();
        }
        self.selected_ids
            .retain(|id| find_layer(&self.layers, id).is_some());
        if self
            .selected_layer
            .as_deref()
            .is_none_or(|id| find_layer(&self.layers, id).is_none())
        {
            self.selected_layer = self.selected_ids.last().cloned();
        }
        if let Some(selected) = &self.selected_layer {
            if !self.selected_ids.contains(selected) {
                self.selected_ids.push(selected.clone());
            }
        }
        self.inspector_open = self.selected_layer.is_some();
    }

    pub(crate) fn select_siblings(&mut self, ids: Vec<LayerId>) -> Result<(), String> {
        fn locate(layers: &[Layer], id: &str, path: &mut Vec<LayerId>) -> bool {
            for layer in layers {
                if layer.id == id {
                    return true;
                }
                if !layer.children.is_empty() {
                    path.push(layer.id.clone());
                    if locate(&layer.children, id, path) {
                        return true;
                    }
                    path.pop();
                }
            }
            false
        }
        let first = ids.first().ok_or("empty selection")?;
        let mut path = vec![];
        if !locate(&self.layers, first, &mut path) {
            return Err(format!("layer not found: {first}"));
        }
        let list = find_list_by_path(&self.layers, &path).ok_or("invalid group path")?;
        if ids.iter().any(|id| !list.iter().any(|l| &l.id == id)) {
            return Err("select layers from one group".into());
        }
        self.set_group_path(path);
        self.select_layer(Some(first.clone()));
        self.multi_select_mode = ids.len() > 1;
        self.selected_ids = ids;
        Ok(())
    }

    pub fn select_layer(&mut self, id: Option<LayerId>) {
        if id != self.selected_layer {
            self.camera_hint_until = None;
            self.effect_detail = None;
            self.effect_guide = false;
            self.transform_channel = Default::default();
            self.blending_open_group = None;
            self.blending_curve_open = false;
            self.color_curve_open = false;
            self.transform_curve_open = false;
            self.key_selection = None;
        }
        self.selected_layer = id.clone();
        self.selected_ids = id.into_iter().collect();
        self.inspector_open = self.selected_layer.is_some();
        self.tab = InspectorTab::LayerActions;
    }

    pub fn toggle_multi_selection(&mut self, id: &str) {
        if let Some(index) = self.selected_ids.iter().position(|selected| selected == id) {
            self.selected_ids.remove(index);
        } else {
            self.selected_ids.push(id.to_owned());
        }
        self.selected_layer = self.selected_ids.last().cloned();
        self.inspector_open = self.selected_layer.is_some();
        self.tab = InspectorTab::LayerActions;
    }

    pub fn select_layer_range(&mut self, ordered_ids: &[LayerId], target: &str) {
        let anchor = self
            .selected_layer
            .as_deref()
            .or_else(|| self.selected_ids.last().map(String::as_str));
        let (Some(anchor_index), Some(target_index)) = (
            anchor.and_then(|anchor| ordered_ids.iter().position(|id| id == anchor)),
            ordered_ids.iter().position(|id| id == target),
        ) else {
            self.select_layer(Some(target.to_owned()));
            return;
        };
        let start = anchor_index.min(target_index);
        let end = anchor_index.max(target_index);
        self.selected_ids = ordered_ids[start..=end].to_vec();
        self.selected_layer = Some(target.to_owned());
        self.inspector_open = true;
        self.tab = InspectorTab::LayerActions;
    }

    pub fn reorder_active_layer(&mut self, id: &str, insertion_index: usize) -> bool {
        let Some(from) = self.active_layers().iter().position(|layer| layer.id == id) else {
            return false;
        };
        let mut target = insertion_index.min(self.active_layers().len());
        if target > from {
            target -= 1;
        }
        let final_index = target.min(self.active_layers().len() - 1);
        if final_index == from {
            return false;
        }
        self.record_history();
        let active = self.active_layers_mut();
        let layer = active.remove(from);
        active.insert(final_index, layer);
        // Selection is keyed by ID and survives a change of stacking order.
        self.dirty = true;
        true
    }

    pub fn set_group_path(&mut self, path: Vec<LayerId>) {
        for id in self.group_path.iter().skip(path.len()).rev() {
            if let Some(group) = find_layer_mut(&mut self.layers, id) {
                group.fit_group();
            }
        }
        if find_list_by_path(&self.layers, &path).is_some() {
            self.group_path = path;
        } else {
            self.group_path.clear();
        }
    }

    pub fn layer_name(&self, id: &str) -> Option<&str> {
        find_layer(&self.layers, id).map(|layer| layer.name.as_str())
    }

    pub fn update_selected_group_name(&mut self, name: String, began_edit: bool, ended_edit: bool) {
        if began_edit && !self.group_rename_active {
            self.record_history();
            self.group_rename_active = true;
        }
        if ended_edit {
            self.group_rename_active = false;
        }
        if let Some(layer) = self.selected_mut().filter(|layer| layer.is_group) {
            if layer.name != name {
                layer.name = name;
                self.dirty = true;
            }
        }
    }

    fn next_group_name(&self) -> String {
        let mut all = Vec::new();
        collect_layers(&self.layers, &mut all);
        let last = all
            .iter()
            .filter(|l| l.is_group)
            .filter_map(|l| l.name.strip_prefix("Group ")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        format!("Group {}", last.saturating_add(1))
    }

    pub fn create_empty_group(&mut self) {
        self.record_history();
        let name = self.next_group_name();
        let mut group = Layer::new(
            name,
            LayerKind::Group,
            "Rectangle",
            Color32::TRANSPARENT,
            self.playhead_sec,
            self.duration_sec,
        );
        group.is_group = true;
        group.start_sec = 0.0;
        group.end_sec = self.duration_sec.max(0.001);
        let id = group.id.clone();
        self.active_layers_mut().insert(0, group);
        self.selected_layer = Some(id.clone());
        self.selected_ids = vec![id];
        self.inspector_open = true;
        self.tab = InspectorTab::LayerActions;
        self.dirty = true;
    }

    pub fn enter_selected_group(&mut self) -> bool {
        let Some(layer) = self.selected() else {
            return false;
        };
        if !layer.is_group {
            return false;
        }
        let id = layer.id.clone();
        if !self
            .active_layers()
            .iter()
            .any(|l| l.id == id && l.is_group)
        {
            return false;
        }
        self.group_path.push(id);
        self.multi_select_mode = false;
        self.ms_align_open = false;
        self.last_tap = None;
        self.select_layer(None);
        true
    }

    pub fn create_group_from_selection(&mut self, mode: GroupMode) -> bool {
        let selected = self
            .selected_ids
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>();
        if selected.is_empty() {
            return false;
        }
        let layers = self.active_layers();
        let Some(insertion) = layers.iter().position(|l| selected.contains(&l.id)) else {
            return false;
        };
        self.record_history();
        let name = self.next_group_name();
        let children: Vec<_> = self
            .active_layers_mut()
            .extract_if(.., |l| selected.contains(&l.id))
            .collect();
        let start = children
            .iter()
            .map(|layer| layer.start_sec)
            .fold(f32::INFINITY, f32::min);
        let end = children
            .iter()
            .map(|layer| layer.end_sec)
            .fold(f32::NEG_INFINITY, f32::max);
        let id = unique_id("group");
        let mut group = Layer::new(
            name,
            LayerKind::Group,
            "Rectangle",
            Color32::TRANSPARENT,
            start,
            end,
        );
        group.id = id.clone();
        group.is_group = true;
        group.group_mode = mode;
        group.start_sec = start;
        group.end_sec = end;
        group.children = children;
        group.fit_group();
        self.ms_align_open = false;
        self.multi_select_mode = false;
        let active = self.active_layers_mut();
        active.insert(insertion.min(active.len()), group);
        self.selected_layer = Some(id.clone());
        self.selected_ids = vec![id];
        self.inspector_open = true;
        self.tab = InspectorTab::LayerActions;
        self.dirty = true;
        true
    }

    pub fn ungroup_selected(&mut self) -> bool {
        let Some(id) = self.selected_layer.clone() else {
            return false;
        };
        let index = self
            .active_layers()
            .iter()
            .position(|layer| layer.id == id && layer.is_group);
        let Some(index) = index else {
            return false;
        };
        self.record_history();
        let mut group = self.active_layers_mut().remove(index);
        let size = [self.project.width as f32, self.project.height as f32];
        crate::rig::bake_ungrouped_tilt(&mut group, size, self.camera_distance.max(1.));
        let ids = group
            .children
            .iter()
            .map(|child| child.id.clone())
            .collect::<Vec<_>>();
        self.active_layers_mut()
            .splice(index..index, group.children.drain(..));
        self.selected_layer = ids.last().cloned();
        self.selected_ids = ids;
        self.dirty = true;
        true
    }

    pub fn delete_selected_layers(&mut self) {
        let ids = if self.selected_ids.is_empty() {
            self.selected_layer.iter().cloned().collect::<Vec<_>>()
        } else {
            self.selected_ids.clone()
        };
        if ids.is_empty() {
            return;
        }
        self.record_history();
        let mut descendants = Vec::new();
        for id in &ids {
            if let Some(layer) = find_layer(&self.layers, id) {
                collect_layers(&layer.children, &mut descendants);
            }
        }
        let ids = ids
            .into_iter()
            .chain(descendants.iter().map(|l| l.id.clone()))
            .collect::<std::collections::HashSet<_>>();
        self.multi_select_mode = false;
        self.ms_align_open = false;
        self.detach_deleted(&ids);
        remove_layers_recursive(&mut self.layers, &ids);
        self.project.tracks.retain(|track| !ids.contains(&track.id));
        let referenced_media = self
            .project
            .tracks
            .iter()
            .flat_map(|track| track.clips.iter().map(|clip| clip.media_id.as_str()))
            .collect::<std::collections::HashSet<_>>();
        self.project
            .media
            .retain(|media| referenced_media.contains(media.id.as_str()));
        for id in &ids {
            self.image_previews.remove(id);
            self.image_previews.remove(&fill_preview_key(id));
        }
        self.selected_ids.clear();
        self.selected_layer = None;
        self.inspector_open = false;
        self.tab = InspectorTab::LayerActions;
        if find_list_by_path(&self.layers, &self.group_path).is_none() {
            self.group_path.clear();
        }
        self.dirty = true;
    }

    pub fn align_selected(&mut self, alignment: LayerAlignment) {
        let ids = self
            .selected_ids
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>();
        let minimum = if matches!(
            alignment,
            LayerAlignment::DistributeH | LayerAlignment::DistributeV
        ) {
            3
        } else {
            2
        };
        if ids.len() < minimum {
            return;
        }
        let selected = self
            .active_layers()
            .iter()
            .filter(|layer| ids.contains(&layer.id))
            .map(|layer| (layer.id.clone(), normalized_layer_bounds(layer)))
            .collect::<Vec<_>>();
        if selected.len() < minimum {
            return;
        }
        let left = selected
            .iter()
            .map(|(_, bounds)| bounds[0])
            .fold(f32::INFINITY, f32::min);
        let right = selected
            .iter()
            .map(|(_, bounds)| bounds[2])
            .fold(f32::NEG_INFINITY, f32::max);
        let top = selected
            .iter()
            .map(|(_, bounds)| bounds[1])
            .fold(f32::INFINITY, f32::min);
        let bottom = selected
            .iter()
            .map(|(_, bounds)| bounds[3])
            .fold(f32::NEG_INFINITY, f32::max);
        let center_x = (left + right) * 0.5;
        let center_y = (top + bottom) * 0.5;
        let mut targets = std::collections::HashMap::new();
        if matches!(
            alignment,
            LayerAlignment::DistributeH | LayerAlignment::DistributeV
        ) {
            let horizontal = alignment == LayerAlignment::DistributeH;
            let start = usize::from(!horizontal);
            let end = start + 2;
            let cross_start = usize::from(horizontal);
            let cross_end = cross_start + 2;
            let mut ordered = selected.clone();
            ordered.sort_by(|left, right| left.1[start].total_cmp(&right.1[start]));
            let total_size = ordered
                .iter()
                .map(|(_, bounds)| bounds[end] - bounds[start])
                .sum::<f32>();
            let span = ordered
                .last()
                .zip(ordered.first())
                .map_or(0.0, |(last, first)| last.1[end] - first.1[start]);
            let gap = (span - total_size) / (ordered.len() - 1) as f32;
            let mut cursor = ordered.first().map_or(0.0, |first| first.1[start]);
            let cross_center = (selected
                .iter()
                .map(|(_, bounds)| (bounds[cross_start] + bounds[cross_end]) * 0.5)
                .fold(f32::INFINITY, f32::min)
                + selected
                    .iter()
                    .map(|(_, bounds)| (bounds[cross_start] + bounds[cross_end]) * 0.5)
                    .fold(f32::NEG_INFINITY, f32::max))
                * 0.5;
            for (id, bounds) in ordered {
                let size = bounds[end] - bounds[start];
                let target_center = cursor + size * 0.5;
                let current_center = (bounds[start] + bounds[end]) * 0.5;
                let current_cross = (bounds[cross_start] + bounds[cross_end]) * 0.5;
                let mut delta = [0.0, 0.0];
                delta[usize::from(!horizontal)] = target_center - current_center;
                delta[usize::from(horizontal)] = cross_center - current_cross;
                targets.insert(id, delta);
                cursor += size + gap;
            }
        } else {
            for (id, bounds) in &selected {
                let mut delta = [0.0, 0.0];
                match alignment {
                    LayerAlignment::Left => delta[0] = left - bounds[0],
                    LayerAlignment::CenterH => delta[0] = center_x - (bounds[0] + bounds[2]) * 0.5,
                    LayerAlignment::Right => delta[0] = right - bounds[2],
                    LayerAlignment::Top => delta[1] = top - bounds[1],
                    LayerAlignment::CenterV => delta[1] = center_y - (bounds[1] + bounds[3]) * 0.5,
                    LayerAlignment::Bottom => delta[1] = bottom - bounds[3],
                    LayerAlignment::DistributeH | LayerAlignment::DistributeV => {}
                }
                targets.insert(id.clone(), delta);
            }
        }
        self.record_history();
        for layer in self
            .active_layers_mut()
            .iter_mut()
            .filter(|layer| targets.contains_key(&layer.id))
        {
            if let Some(delta) = targets.get(&layer.id) {
                translate_layer(layer, *delta);
            }
        }
        self.dirty = true;
    }

    pub fn apply_multi_timing(&mut self, action: MultiTimingAction) {
        let ids = self
            .selected_ids
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>();
        if ids.is_empty() {
            return;
        }
        let selected = self
            .active_layers()
            .iter()
            .filter(|layer| ids.contains(&layer.id))
            .map(|layer| (layer.id.clone(), layer.start_sec, layer.end_sec))
            .collect::<Vec<_>>();
        if selected.is_empty() {
            return;
        }
        self.record_history();
        let playhead = self.playhead_sec;
        let duration = self.duration_sec.max(0.0);
        match action {
            MultiTimingAction::TrimToPlayhead => {
                for (id, start, end) in selected {
                    if start < playhead && end > playhead {
                        if let Some(layer) = self
                            .active_layers_mut()
                            .iter_mut()
                            .find(|layer| layer.id == id)
                        {
                            layer.end_sec = playhead.max(start + 0.001);
                        }
                    }
                }
            }
            MultiTimingAction::MoveToPlayhead => {
                for (id, start, end) in selected {
                    let length = end - start;
                    let new_start = playhead.clamp(0.0, (duration - length).max(0.0));
                    if let Some(layer) = self
                        .active_layers_mut()
                        .iter_mut()
                        .find(|layer| layer.id == id)
                    {
                        layer.shift_time(new_start - layer.start_sec);
                    }
                }
            }
            MultiTimingAction::AlignStart => {
                let target = selected
                    .iter()
                    .map(|(_, start, _)| *start)
                    .fold(f32::INFINITY, f32::min);
                for (id, start, end) in selected {
                    let length = end - start;
                    if let Some(layer) = self
                        .active_layers_mut()
                        .iter_mut()
                        .find(|layer| layer.id == id)
                    {
                        layer.shift_time(target - layer.start_sec);
                        layer.end_sec = (target + length).min(duration);
                    }
                }
            }
            MultiTimingAction::AlignEnd => {
                let target = selected
                    .iter()
                    .map(|(_, _, end)| *end)
                    .fold(f32::NEG_INFINITY, f32::max);
                for (id, start, end) in selected {
                    let length = end - start;
                    if let Some(layer) = self
                        .active_layers_mut()
                        .iter_mut()
                        .find(|layer| layer.id == id)
                    {
                        let start = (target.min(duration) - length).max(0.);
                        layer.shift_time(start - layer.start_sec);
                    }
                }
            }
            MultiTimingAction::Sequence => {
                // Follow track order. For long selections shrink the slots so even
                // the last clip stays inside the project.
                let slot = duration * (0.96 / selected.len() as f32).min(0.32);
                for (index, layer) in self
                    .active_layers_mut()
                    .iter_mut()
                    .filter(|layer| ids.contains(&layer.id))
                    .enumerate()
                {
                    layer.shift_time(index as f32 * slot - layer.start_sec);
                    layer.end_sec = (index + 1) as f32 * slot;
                }
            }
        }
        self.dirty = true;
    }

    pub fn copy_selected_layers(&mut self) {
        let ids = self.effective_selection();
        self.clipboard = self
            .active_layers()
            .iter()
            .filter(|layer| ids.contains(&layer.id))
            .cloned()
            .collect();
        if self.clipboard.is_empty() {
            self.status = Some("Select layers to copy".to_owned());
        } else {
            self.status = Some(format!("Copied {} layer(s)", self.clipboard.len()));
        }
    }

    pub fn save_selected_preset(&mut self) {
        let ids = self.effective_selection();
        let layers = self
            .active_layers()
            .iter()
            .filter(|layer| ids.contains(&layer.id))
            .cloned()
            .collect::<Vec<_>>();
        if layers.is_empty() {
            self.status = Some("Select layers to save as a preset".to_owned());
            return;
        }
        let name = layers.first().map_or_else(
            || "Layer Preset".to_owned(),
            |layer| format!("{} Preset", layer.name),
        );
        self.record_history();
        self.layer_presets.push(LayerPreset { name, layers });
        self.dirty = true;
        self.status = Some("Layer preset saved".to_owned());
    }

    pub fn apply_layer_preset(&mut self, index: usize) {
        let Some(preset) = self.layer_presets.get(index) else {
            self.status = Some("Layer preset not found".to_owned());
            return;
        };
        if preset.layers.is_empty() {
            self.status = Some("Layer preset is empty".to_owned());
            return;
        }
        self.clipboard = preset.layers.clone();
        self.paste_style_to_selected();
    }

    pub fn paste_selected_layers(&mut self) {
        if self.clipboard.is_empty() {
            self.status = Some("Clipboard is empty".to_owned());
            return;
        }
        let sources = self.clipboard.clone();
        self.insert_layer_copies(sources);
    }

    pub fn duplicate_selected_layers(&mut self) {
        let ids = self.effective_selection();
        let layers = self
            .active_layers()
            .iter()
            .filter(|layer| ids.contains(&layer.id))
            .cloned()
            .collect::<Vec<_>>();
        if layers.is_empty() {
            self.status = Some("Select layers to duplicate".to_owned());
            return;
        }
        let count = layers.len();
        self.insert_layer_copies(layers);
        self.status = Some(format!("Duplicated {count} layer(s)"));
    }

    fn effective_selection(&self) -> std::collections::HashSet<LayerId> {
        if self.selected_ids.is_empty() {
            self.selected_layer.iter().cloned().collect()
        } else {
            self.selected_ids.iter().cloned().collect()
        }
    }

    fn copy_resources(&mut self, clones: &[Layer], mappings: &[(LayerId, LayerId)]) {
        let mut copied_tracks = Vec::new();
        let mut copied_previews = Vec::new();
        for (old_id, new_id) in mappings {
            if let Some(preview) = self.image_previews.get(&fill_preview_key(old_id)).cloned() {
                copied_previews.push((fill_preview_key(new_id), preview));
            }
            if let Some(mut track) = self
                .project
                .tracks
                .iter()
                .find(|track| track.id == *old_id)
                .cloned()
            {
                track.id = new_id.clone();
                track.name = find_layer(clones, new_id)
                    .map_or_else(|| track.name.clone(), |layer| layer.name.clone());
                for clip in &mut track.clips {
                    clip.id = unique_id("clip");
                }
                copied_tracks.push(track);
            }
            if let Some(preview) = self.image_previews.get(old_id).cloned() {
                copied_previews.push((new_id.clone(), preview));
            }
        }
        self.project.tracks.extend(copied_tracks);
        self.image_previews.extend(copied_previews);
    }

    fn insert_layer_copies(&mut self, sources: Vec<Layer>) {
        self.record_history();
        let mut mappings = Vec::new();
        let mut clones = sources
            .into_iter()
            .map(|mut layer| {
                let old_name = layer.name.clone();
                regenerate_layer_ids(&mut layer, &mut mappings);
                layer.name = format!("{old_name} Copy");
                layer
            })
            .collect::<Vec<_>>();
        let ids = clones
            .iter()
            .map(|layer| layer.id.clone())
            .collect::<Vec<_>>();
        crate::rig::remap(&mut clones, &mappings);
        self.copy_resources(&clones, &mappings);
        self.active_layers_mut().splice(0..0, clones);
        self.selected_layer = ids.first().cloned();
        self.selected_ids = ids;
        self.inspector_open = true;
        self.dirty = true;
    }

    pub fn paste_style_to_selected(&mut self) {
        let Some(source) = self.clipboard.first().cloned() else {
            self.status = Some("Copy a layer before pasting its style".to_owned());
            return;
        };
        let ids = self.effective_selection();
        if ids.is_empty() {
            return;
        }
        let fill_preview = self
            .image_previews
            .get(&fill_preview_key(&source.id))
            .cloned();
        let preview_targets = self
            .active_layers()
            .iter()
            .filter(|layer| ids.contains(&layer.id))
            .map(|layer| fill_preview_key(&layer.id))
            .collect::<Vec<_>>();
        self.record_history();
        for layer in self
            .active_layers_mut()
            .iter_mut()
            .filter(|layer| ids.contains(&layer.id))
        {
            layer.color = source.color;
            layer.fill_mode = source.fill_mode;
            layer.gradient_type = source.gradient_type;
            layer.gradient_angle = source.gradient_angle;
            layer.gradient_stops = source.gradient_stops;
            layer.active_gradient_stop = source.active_gradient_stop;
            layer.fill_media_source = source.fill_media_source.clone();
            layer.fill_media_name = source.fill_media_name.clone();
            layer.fill_media_fit = source.fill_media_fit;
            layer.opacity = source.opacity;
            layer.blend_mode = source.blend_mode;
            layer.stroke_color = source.stroke_color;
            layer.stroke_enabled = source.stroke_enabled;
            layer.stroke_width = source.stroke_width;
            layer.stroke_cap = source.stroke_cap;
            layer.stroke_join = source.stroke_join;
            layer.stroke_start = source.stroke_start;
            layer.stroke_end = source.stroke_end;
            layer.border_added = source.border_added;
            layer.border_enabled = source.border_enabled;
            layer.border_color = source.border_color;
            layer.border_width = source.border_width;
            layer.border_position = source.border_position;
            layer.shadow_enabled = source.shadow_enabled;
            layer.shadow_color = source.shadow_color;
            layer.shadow_size = source.shadow_size;
            layer.shadow_alpha = source.shadow_alpha;
        }
        if let Some(preview) = fill_preview {
            self.image_previews.extend(
                preview_targets
                    .into_iter()
                    .map(|key| (key, preview.clone())),
            );
        }
        self.dirty = true;
    }

    pub fn add_layer(&mut self, kind: LayerKind, label: &str, shape: &str, color: Color32) {
        self.record_history();
        let count = self
            .active_layers()
            .iter()
            .filter(|layer| layer.name.starts_with(label))
            .count();
        let mut layer = Layer::new(
            format!("{label} {}", count + 1),
            kind,
            shape,
            color,
            self.playhead_sec,
            self.duration_sec,
        );
        if shape == "Bar" {
            layer.scale[1] = 0.07;
        } else if kind == LayerKind::Shape && shape == "Circle" {
            let w = self.project.width.max(1) as f32;
            let h = self.project.height.max(1) as f32;
            let diameter = 0.32 * w.min(h);
            layer.scale = [diameter / w, diameter / h];
        }
        self.multi_select_mode = false;
        self.ms_align_open = false;
        self.select_layer(Some(layer.id.clone()));
        self.active_layers_mut().insert(0, layer);
        self.dirty = true;
        self.status = Some(format!("{label} added"));
    }

    pub(crate) fn has_marker_at_playhead(&self) -> bool {
        let frame = self.frame(self.playhead_sec);
        self.markers.iter().any(|&time| self.frame(time) == frame)
    }

    pub fn add_marker(&mut self) {
        let frame = self.frame(self.playhead_sec);
        if let Some(i) = self.markers.iter().position(|&time| self.frame(time) == frame) {
            self.record_history();
            self.markers.remove(i);
            self.dirty = true;
            self.status = Some("Marker removed".into());
            return;
        }
        self.record_history();
        self.markers
            .push(self.frame(self.playhead_sec) as f32 / self.fps());
        self.markers.sort_by(|left, right| left.total_cmp(right));
        self.dirty = true;
        self.status = Some("Marker added at playhead".into());
    }

    fn keyframe_times(&self) -> Vec<f32> {
        let mut times = Vec::new();
        let fps = self.fps().max(1.);
        if let Some(layer) = self.selected() {
            fn collect(layer: &crate::state::Layer, out: &mut Vec<f32>, fps: f32) {
                for k in &layer.transform_keyframes { out.push(k.time_sec); }
                for k in &layer.color_keyframes { out.push(k.time_sec); }
                for k in &layer.volume_keyframes { out.push(k.time_sec); }
                for e in &layer.effects {
                    for (_prop, keys) in &e.keyframes {
                        for k in keys { out.push(k.frame as f32 / fps); }
                    }
                }
                for c in &layer.children { collect(c, out, fps); }
            }
            collect(layer, &mut times, fps);
        }
        for &m in &self.markers { times.push(m); }
        times.sort_by(|a, b| a.total_cmp(b));
        times.dedup_by(|a, b| (*a - *b).abs() < 0.5 / fps);
        times
    }

    pub fn goto_prev_key_or_marker(&mut self) {
        let now = self.playhead_sec;
        let eps = 0.5 / self.fps().max(1.);
        let times = self.keyframe_times();
        if let Some(t) = times.into_iter().rev().find(|&t| t < now - eps) {
            self.seek(t);
            self.status = Some("Previous keyframe/marker".into());
        } else {
            self.seek(0.0);
        }
    }

    pub fn goto_next_key_or_marker(&mut self) {
        let now = self.playhead_sec;
        let eps = 0.5 / self.fps().max(1.);
        let times = self.keyframe_times();
        if let Some(t) = times.into_iter().find(|t| *t > now + eps) {
            self.seek(t);
            self.status = Some("Next keyframe/marker".into());
        } else {
            self.seek(self.duration_sec);
        }
    }

    pub fn split_at_playhead(&mut self) {
        let Some(index) = self
            .active_layers()
            .iter()
            .position(|layer| Some(layer.id.as_str()) == self.selected_layer.as_deref())
        else {
            self.status = Some("Select a layer to split".into());
            return;
        };
        let start = self.active_layers()[index].start_sec;
        let end = self.active_layers()[index].end_sec;
        if self.playhead_sec <= start || self.playhead_sec >= end {
            self.status = Some("Place the playhead inside the selected layer".into());
            return;
        }
        self.record_history();
        let mut right = self.active_layers()[index].clone();
        let mut mappings = Vec::new();
        regenerate_layer_ids(&mut right, &mut mappings);
        crate::rig::remap(std::slice::from_mut(&mut right), &mappings);
        right.name.push_str(" 2");
        let elapsed = crate::audio::source_elapsed(&right, self.playhead_sec) as f32;
        right.start_sec = self.playhead_sec;
        self.active_layers_mut()[index].end_sec = self.playhead_sec;
        self.copy_resources(std::slice::from_ref(&right), &mappings);
        crate::audio::advance_in(&mut self.project, &right.id, elapsed);
        self.select_layer(Some(right.id.clone()));
        self.active_layers_mut().insert(index, right);
        self.dirty = true;
        self.status = Some("Layer split at playhead".into());
    }

    pub(crate) fn effective_preview_scale(&self) -> f32 {
        preview_quality_scale(self.preview_quality, self.playing)
    }

    pub(crate) fn set_motion_blur_samples(&mut self, samples: u8) {
        let samples = samples.clamp(1, MAX_MOTION_BLUR_SAMPLES);
        self.motion_blur_samples = samples;
        self.project.metadata.insert(
            MOTION_BLUR_METADATA_KEY.into(),
            serde_json::json!(samples),
        );
        self.dirty = true;
    }

    pub fn sync_project(&mut self) -> Result<(), String> {
        let layers = serde_json::to_value(&self.layers).map_err(|error| error.to_string())?;
        self.sync_project_with_layers(layers)
    }

    pub(crate) fn sync_project_with_layers(
        &mut self,
        layers: serde_json::Value,
    ) -> Result<(), String> {
        if self.damaged_layers {
            return Err("An unreadable layer list prevents a safe save. The original project was left intact.".into());
        }
        self.project.metadata.insert(
            MOTION_BLUR_METADATA_KEY.into(),
            serde_json::json!(self.motion_blur_samples.clamp(1, MAX_MOTION_BLUR_SAMPLES)),
        );
        self.project.metadata.insert(
            FOG_METADATA_KEY.into(),
            serde_json::json!(self.fog_settings),
        );
        self.project.metadata.insert(
            CAMERA_METADATA_KEY.into(),
            serde_json::json!([
                self.fov,
                self.camera_distance,
                self.focus_blur,
                self.focus_distance,
                self.depth_of_field,
                self.blur_strength,
                self.fog
            ]),
        );
        let fps = self.project.frame_rate.numerator.max(1) as f64
            / self.project.frame_rate.denominator.max(1) as f64;
        let mut all_layers = Vec::new();
        collect_layers(&self.layers, &mut all_layers);
        for layer in all_layers
            .into_iter()
            .filter(|layer| layer.kind == LayerKind::Media)
        {
            if let Some(track) = self
                .project
                .tracks
                .iter_mut()
                .find(|track| track.id == layer.id)
            {
                track.hidden = !layer.visible;
                track.muted =
                    layer.muted_audio || layer.volume <= 0.0 && layer.volume_keyframes.is_empty();
                if let Some(clip) = track.clips.first_mut() {
                    clip.start_frame = (layer.start_sec.max(0.0) as f64 * fps).round() as u64;
                    let end_frame = (layer.end_sec as f64 * fps).round() as u64;
                    clip.duration_frames = end_frame.saturating_sub(clip.start_frame).max(1);
                    clip.playback_speed = exoalight_shared::project::Rational {
                        numerator: (layer.speed.clamp(0.25, 4.0) * 100.0).round() as u32,
                        denominator: 100,
                    };
                }
            }
        }
        self.project
            .metadata
            .insert(LAYERS_METADATA_KEY.to_owned(), layers);
        let markers = serde_json::to_value(&self.markers).map_err(|error| error.to_string())?;
        self.project
            .metadata
            .insert(MARKERS_METADATA_KEY.to_owned(), markers);
        let presets =
            serde_json::to_value(&self.layer_presets).map_err(|error| error.to_string())?;
        self.project
            .metadata
            .insert(LAYER_PRESETS_METADATA_KEY.to_owned(), presets);
        // Repeated f32 frame/second conversions must not append a blank frame.
        let seconds = self.duration_sec.max(0.) as f64;
        let frames = (seconds * fps).round().max(1.) as u64;
        self.project.duration_frames = frames.max(
            self.project
                .tracks
                .iter()
                .flat_map(|t| &t.clips)
                .filter_map(|c| c.end_frame())
                .max()
                .unwrap_or(1),
        );
        let playhead_frame = (self.playhead_sec.max(0.0) as f64 * fps).round() as u64;
        self.project.metadata.insert(
            PLAYHEAD_METADATA_KEY.to_owned(),
            serde_json::Value::from(playhead_frame.min(self.project.duration_frames)),
        );
        Ok(())
    }

    pub fn seek(&mut self, time: f32) {
        self.timeline_offset_sec = 0.;
        self.playhead_sec = time.clamp(0.0, self.duration_sec.max(0.0));
        for layer in &mut self.layers {
            layer.sample(
                self.playhead_sec,
                self.project.width.max(1) as f32 / self.project.height.max(1) as f32,
            );
        }
    }

    pub fn timecode(&self) -> String {
        self.timecode_at(self.playhead_sec)
    }

    pub fn timecode_at(&self, seconds: f32) -> String {
        self.frame_code(self.frame(seconds))
    }
}

fn seconds_for_project(project: &Project) -> f32 {
    project.duration_frames as f32 * project.frame_rate.denominator as f32
        / project.frame_rate.numerator.max(1) as f32
}

fn layers_from_project_tracks(project: &Project) -> Vec<Layer> {
    let mut layers = Vec::new();
    for track in &project.tracks {
        let Some(clip) = track.clips.first() else {
            continue;
        };
        let start = clip.start_frame as f32 * project.frame_rate.denominator as f32
            / project.frame_rate.numerator.max(1) as f32;
        let end = clip.end_frame().unwrap_or(clip.start_frame) as f32
            * project.frame_rate.denominator as f32
            / project.frame_rate.numerator.max(1) as f32;
        let mut layer = Layer::new(
            track.name.clone(),
            LayerKind::Media,
            "media",
            LayerKind::Media.timeline_color(),
            start,
            end,
        );
        layer.id = track.id.clone();
        layer.visible = !track.hidden;
        layer.muted_audio = track.muted;
        layer.speed =
            clip.playback_speed.numerator as f32 / clip.playback_speed.denominator.max(1) as f32;
        layer.start_sec = start;
        layer.end_sec = end;
        if track.kind == exoalight_shared::project::TrackKind::Audio {
            layer.shape = "Audio Track".into();
            layers.push(layer);
            continue;
        }
        if let Some(media) = project.media.iter().find(|m| m.id == clip.media_id) {
            if media.kind == exoalight_shared::project::MediaKind::Video
                && media.uri.starts_with("data:video/")
            {
                layer.shape = "Video".into();
                layer.scale = [1., 1.];
            } else {
                layer.source = Some(media.uri.clone());
            }
        }
        layers.push(layer);
    }
    layers
}

pub fn unique_id(prefix: &str) -> String {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let sequence = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{time}-{sequence}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use exoalight_shared::project::FrameRate;

    fn blank_state() -> EditorState {
        let mut project = Project::new(
            "test-project",
            "Untitled Project",
            1920,
            1080,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        project.duration_frames = 480;
        EditorState::new(project, None)
    }

    #[test]
    fn split_nested_child_preserves_scope_and_undo() {
        let mut s = blank_state();
        s.create_empty_group();
        assert!(s.enter_selected_group());
        for name in ["One", "Two", "Three"] {
            s.add_layer(LayerKind::Shape, name, "Rectangle", Color32::WHITE);
        }
        s.select_layer(Some(s.active_layers()[2].id.clone()));
        s.seek(2.0);
        s.split_at_playhead();
        assert_eq!(s.active_layers().len(), 4);
        assert_eq!(
            s.selected_ids.as_slice(),
            std::slice::from_ref(&s.active_layers()[2].id)
        );
        assert_eq!(s.active_layers()[3].end_sec, 2.0);
        s.undo();
        assert_eq!(s.group_path.len(), 1);
        assert_eq!(s.active_layers().len(), 3);
        s.redo();
        assert_eq!(s.active_layers().len(), 4);
    }

    #[test]
    fn history_keeps_last_forty_and_shares_images() {
        let mut s = blank_state();
        s.add_layer(LayerKind::Shape, "One", "Rectangle", Color32::WHITE);
        let payload: std::sync::Arc<str> = "builtin:Cyber Grid".into();
        s.layers[0].fill_media_source = Some(payload.clone());
        for i in 1..=54 {
            s.record_history();
            s.layers[0].rotation = i as f32;
        }
        assert_eq!(s.undo_stack.len(), 40);
        assert!(std::sync::Arc::ptr_eq(
            &payload,
            s.undo_stack[0].layers[0]
                .fill_media_source
                .as_ref()
                .unwrap()
        ));
        s.undo();
        assert_eq!(s.layers[0].rotation, 53.0);
        for _ in 0..39 {
            s.undo();
        }
        assert_eq!(s.layers[0].rotation, 14.0);
        s.redo();
        assert_eq!(s.layers[0].rotation, 15.0);
    }

    #[test]
    fn playback_interpolates_nested_keys_and_camera_round_trips() {
        let mut s = blank_state();
        s.create_empty_group();
        assert!(s.enter_selected_group());
        s.add_layer(LayerKind::Shape, "One", "Rectangle", Color32::WHITE);
        let layer = s.selected_mut().unwrap();
        layer.opacity_easing = BorderShadowEasing::EaseIn;
        layer.opacity_keyframes = vec![
            OpacityKeyframe {
                curve: None,
                time_sec: 0.0,
                opacity: 0.0,
            },
            OpacityKeyframe {
                curve: None,
                time_sec: 4.0,
                opacity: 1.0,
            },
        ];
        s.seek(2.0);
        assert_eq!(s.selected().unwrap().opacity, 0.25);
        s.fog = true;
        s.fov = 76.0;
        s.sync_project().unwrap();
        let loaded = EditorState::new(s.project, None);
        assert!(loaded.fog);
        assert_eq!(loaded.fov, 76.0);
    }

    #[test]
    fn new_project_has_no_layers_and_layer_edits_undo_and_redo() {
        let mut state = blank_state();
        assert!(state.layers.is_empty());
        assert!(state.selected_layer.is_none());
        assert!(!state.inspector_open);
        assert_eq!(state.tab, InspectorTab::LayerActions);
        assert!(!state.border_shadow_curve_open);
        assert_eq!(state.transform_subtab, TransformSubTab::Position);
        assert!(!state.transform_curve_open);
        assert!(state
            .effect_catalog
            .as_ref()
            .and_then(|catalog| catalog.get("brightnesscontrast"))
            .is_some());

        state.add_layer(
            LayerKind::Shape,
            "Rectangle",
            "Rectangle",
            Color32::from_rgb(0, 200, 150),
        );
        assert_eq!(state.layers.len(), 1);
        assert!(state.selected_layer.is_some());
        assert!(state.inspector_open);
        state.undo();
        assert!(state.layers.is_empty());
        assert!(state.selected_layer.is_none());
        assert!(!state.inspector_open);
        state.redo();
        assert_eq!(state.layers.len(), 1);
    }

    #[test]
    fn nested_groups_and_multiselect_snapshot_defaults_work() {
        let mut state = blank_state();
        state.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::WHITE);
        let first = state.selected_layer.clone().unwrap();
        state.add_layer(LayerKind::Shape, "Circle", "Circle", Color32::WHITE);
        let second = state.selected_layer.clone().unwrap();
        state.selected_ids = vec![first, second];

        assert!(state.create_group_from_selection(GroupMode::Normal));
        assert_eq!(state.layers.len(), 1);
        assert!(state.layers[0].is_group);
        assert_eq!(state.layers[0].children.len(), 2);

        let group_id = state.layers[0].id.clone();
        assert!(state.enter_selected_group());
        assert_eq!(state.group_path, vec![group_id]);
        assert_eq!(state.active_layers().len(), 2);

        state.selected_ids = state
            .active_layers()
            .iter()
            .map(|layer| layer.id.clone())
            .collect();
        assert!(state.create_group_from_selection(GroupMode::Exclude));
        let nested_id = state.selected_layer.clone().unwrap();
        assert!(state.enter_selected_group());
        assert_eq!(state.group_path.len(), 2);
        assert_eq!(state.group_path[1], nested_id);

        let snapshot = state.snapshot();
        assert_eq!(snapshot.group_path, state.group_path);
        assert_eq!(snapshot.selected_ids, state.selected_ids);
    }

    #[test]
    fn grouping_undo_redo_restores_nested_tree_and_selection() {
        let mut state = blank_state();
        state.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::WHITE);
        let first = state.selected_layer.clone().unwrap();
        state.add_layer(LayerKind::Shape, "Circle", "Circle", Color32::WHITE);
        let second = state.selected_layer.clone().unwrap();
        state.selected_ids = vec![first.clone(), second.clone()];

        assert!(state.create_group_from_selection(GroupMode::Mask));
        let group_id = state.selected_layer.clone().unwrap();
        state.undo();
        assert_eq!(state.layers.len(), 2);
        assert_eq!(state.selected_ids, vec![first, second]);
        assert!(state.selected_layer.is_some());
        state.redo();
        assert_eq!(state.layers.len(), 1);
        assert_eq!(state.layers[0].id, group_id);
        assert_eq!(state.selected_ids, vec![group_id]);
        assert_eq!(state.layers[0].group_mode, GroupMode::Mask);
    }

    #[test]
    fn deep_duplicate_regenerates_group_and_child_ids_without_overwriting_clipboard() {
        let mut state = blank_state();
        state.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::WHITE);
        let first = state.selected_layer.clone().unwrap();
        state.add_layer(LayerKind::Shape, "Circle", "Circle", Color32::WHITE);
        let second = state.selected_layer.clone().unwrap();
        state.selected_ids = vec![first, second];
        assert!(state.create_group_from_selection(GroupMode::Normal));
        let source = state.layers[0].clone();
        state.clipboard = vec![Layer::new(
            "Clipboard".to_owned(),
            LayerKind::Text,
            "Text",
            Color32::WHITE,
            0.0,
            1.0,
        )];
        let clipboard_id = state.clipboard[0].id.clone();

        state.duplicate_selected_layers();
        assert_eq!(state.layers.len(), 2);
        let duplicate = &state.layers[0];
        assert!(duplicate.is_group);
        assert_ne!(duplicate.id, source.id);
        assert_eq!(duplicate.children.len(), source.children.len());
        for (new, old) in duplicate.children.iter().zip(&source.children) {
            assert_ne!(new.id, old.id);
        }
        assert_eq!(state.clipboard[0].id, clipboard_id);
    }

    #[test]
    fn nested_group_metadata_and_path_fallback_survive_project_round_trip() {
        let mut state = blank_state();
        state.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::WHITE);
        let first = state.selected_layer.clone().unwrap();
        state.add_layer(LayerKind::Shape, "Circle", "Circle", Color32::WHITE);
        let second = state.selected_layer.clone().unwrap();
        state.selected_ids = vec![first, second];
        assert!(state.create_group_from_selection(GroupMode::Normal));
        let outer_id = state.selected_layer.clone().unwrap();
        assert!(state.enter_selected_group());
        state.add_layer(LayerKind::Shape, "Star", "Star", Color32::WHITE);
        state.add_layer(LayerKind::Shape, "Triangle", "Triangle", Color32::WHITE);
        let inner_a = state.selected_layer.clone().unwrap();
        let inner_b = state.layers[0].children[1].id.clone();
        state.selected_ids = vec![inner_a, inner_b];
        assert!(state.create_group_from_selection(GroupMode::Exclude));
        let inner_id = state.selected_layer.clone().unwrap();
        assert!(state.enter_selected_group());
        assert_eq!(state.group_path, vec![outer_id.clone(), inner_id]);

        state.sync_project().unwrap();
        let reopened = EditorState::new(state.project.clone(), None);
        assert!(reopened.layers[0].is_group);
        assert!(reopened.layers[0].children[0].is_group);
        assert_eq!(
            reopened.layers[0].children[0].group_mode,
            GroupMode::Exclude
        );
        state.set_group_path(vec!["deleted-group".to_owned()]);
        assert!(state.group_path.is_empty());
        assert_eq!(state.active_layers().len(), 1);
    }

    #[test]
    fn saved_layer_presets_persist_and_apply_style() {
        let mut state = blank_state();
        state.add_layer(
            LayerKind::Shape,
            "Rectangle",
            "Rectangle",
            Color32::from_rgb(220, 30, 40),
        );
        let first_id = state.selected_layer.clone().unwrap();
        state.add_layer(
            LayerKind::Shape,
            "Circle",
            "Circle",
            Color32::from_rgb(20, 30, 40),
        );
        let second_id = state.selected_layer.clone().unwrap();
        state.select_layer(Some(first_id));
        state.save_selected_preset();
        assert_eq!(state.layer_presets.len(), 1);

        state.select_layer(Some(second_id.clone()));
        state.apply_layer_preset(0);
        assert_eq!(state.selected().unwrap().color, [220, 30, 40, 255]);

        state.sync_project().unwrap();
        let reopened = EditorState::new(state.project.clone(), None);
        assert_eq!(reopened.layer_presets.len(), 1);
        assert_eq!(
            reopened.layer_presets[0].layers[0].color,
            [220, 30, 40, 255]
        );
    }

    #[test]
    fn alignment_and_multi_timing_each_record_one_undo_snapshot() {
        let mut state = blank_state();
        state.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::WHITE);
        let first = state.selected_layer.clone().unwrap();
        state.add_layer(LayerKind::Shape, "Circle", "Circle", Color32::WHITE);
        let second = state.selected_layer.clone().unwrap();
        if let Some(layer) = state.layers.iter_mut().find(|layer| layer.id == first) {
            layer.position = [0.25, 0.2];
            layer.start_sec = 1.0;
            layer.end_sec = 3.0;
        }
        if let Some(layer) = state.layers.iter_mut().find(|layer| layer.id == second) {
            layer.position = [0.75, 0.8];
            layer.start_sec = 4.0;
            layer.end_sec = 7.0;
        }
        state.selected_ids = vec![first.clone(), second.clone()];
        let before_alignment = state.undo_stack.len();
        state.align_selected(LayerAlignment::CenterH);
        assert_eq!(state.undo_stack.len(), before_alignment + 1);
        let layers = &state.layers;
        assert_eq!(layers[0].position[0], layers[1].position[0]);

        state.playhead_sec = 8.0;
        let before_timing = state.undo_stack.len();
        state.apply_multi_timing(MultiTimingAction::MoveToPlayhead);
        assert_eq!(state.undo_stack.len(), before_timing + 1);
        assert!(state.layers.iter().all(|layer| layer.start_sec > 0.0));
    }

    #[test]
    fn polling_saved_drawing_preserves_project_identity() {
        // The editor compares project metadata to decide whether to
        // replace the session, which would discard selection and history.
        let mut state = blank_state();
        state.add_layer(LayerKind::Drawing, "Drawing", "Drawing", Color32::BLUE);
        state.layers[0].strokes.push(LayerStroke {
            points: (0..128)
                .map(|i| [i as f32 / 715., (i + 7) as f32 / 402.])
                .collect(),
            color: [0, 0, 255, 255],
            size: 5. / 402.,
        });
        state.sync_project().unwrap();
        let bytes = serde_json::to_vec(&state.project).unwrap();
        let echoed: Project = serde_json::from_slice(&bytes).unwrap();
        assert!(
            state.project == echoed,
            "poll would replace the current editor"
        );
    }

    #[test]
    fn group_gestures_preserve_nested_geometry_and_key_times() {
        let mut state = blank_state();
        state.add_layer(LayerKind::Shape, "Bottom", "Rectangle", Color32::WHITE);
        state.layers[0].position = [0.25, 0.5];
        state.layers[0].opacity_keyframes.push(OpacityKeyframe {
            curve: None,
            time_sec: 1.,
            opacity: 0.7,
        });
        state.add_layer(LayerKind::Shape, "Top", "Rectangle", Color32::WHITE);
        state.layers[0].position = [0.75, 0.5];
        state.selected_ids = state.layers.iter().map(|l| l.id.clone()).collect();
        assert!(state.create_group_from_selection(GroupMode::Normal));
        let group = &mut state.layers[0];
        let pose = group.pose();
        group.rotation = 90.;
        group.scale = group.scale.map(|s| s * 0.5);
        group.transform_contents(pose, 2.);
        assert!((group.children[0].position[1] - 0.75).abs() < 0.001);
        assert!((group.children[1].position[1] - 0.25).abs() < 0.001);
        group.shift_time(2.);
        assert_eq!(group.children[1].opacity_keyframes[0].time_sec, 3.);
        assert_eq!(group.children[0].start_sec, 2.);
        assert!(state.ungroup_selected());
        assert_eq!(state.layers[0].rotation, 90.);
        assert_eq!(state.layers[0].scale, [0.16, 0.16]);
    }

    #[test]
    fn deep_scope_survives_deleting_an_ancestor_and_undoing() {
        let mut state = blank_state();
        for _ in 0..32 {
            state.create_empty_group();
            assert!(state.enter_selected_group());
        }
        state.add_layer(LayerKind::Shape, "Inside", "Rectangle", Color32::WHITE);
        assert_eq!(state.group_path.len(), 32);
        state.selected_ids = vec![state.layers[0].id.clone()];
        state.selected_layer = state.selected_ids.first().cloned();
        state.delete_selected_layers();
        assert!(state.group_path.is_empty());
        assert!(state.layers.is_empty());
        state.undo();
        assert_eq!(state.group_path.len(), 32);
        assert_eq!(state.active_layers().len(), 1);
    }

    #[test]
    fn sequence_follows_track_order_and_fits_long_selections() {
        let mut state = blank_state();
        for _ in 0..16 {
            state.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::WHITE);
        }
        state.selected_ids = state.layers.iter().rev().map(|l| l.id.clone()).collect();
        state.apply_multi_timing(MultiTimingAction::Sequence);
        let mut cursor = 0.0;
        for layer in &state.layers {
            assert_eq!(layer.start_sec, cursor);
            assert!(layer.end_sec > cursor && layer.end_sec <= state.duration_sec);
            cursor = layer.end_sec;
        }
        assert!((cursor - 0.96 * state.duration_sec).abs() < 0.001);
    }

    #[test]
    fn alignment_uses_rotated_bounds_and_distribution_uses_even_gaps() {
        let mut state = blank_state();
        for name in ["One", "Two", "Three"] {
            state.add_layer(LayerKind::Shape, name, "Rectangle", Color32::WHITE);
        }
        let ids = state
            .layers
            .iter()
            .map(|layer| layer.id.clone())
            .collect::<Vec<_>>();
        for (index, id) in ids.iter().enumerate() {
            let layer = state
                .layers
                .iter_mut()
                .find(|layer| layer.id == *id)
                .unwrap();
            layer.position = [0.2 + index as f32 * 0.3, 0.5];
            layer.scale = [[0.1, 0.12], [0.2, 0.15], [0.15, 0.18]][index];
            layer.rotation = if index == 1 { 45.0 } else { 0.0 };
        }

        state.selected_ids = ids.clone();
        state.align_selected(LayerAlignment::DistributeH);
        let bounds = ids
            .iter()
            .map(|id| {
                normalized_layer_bounds(state.layers.iter().find(|layer| layer.id == *id).unwrap())
            })
            .collect::<Vec<_>>();
        let first_gap = bounds[1][0] - bounds[0][2];
        let second_gap = bounds[2][0] - bounds[1][2];
        assert!((first_gap - second_gap).abs() < 0.0001);

        state.selected_ids = ids[..2].to_vec();
        state.align_selected(LayerAlignment::Left);
        let aligned = state
            .selected_ids
            .iter()
            .map(|id| {
                normalized_layer_bounds(state.layers.iter().find(|layer| layer.id == *id).unwrap())
                    [0]
            })
            .collect::<Vec<_>>();
        assert!((aligned[0] - aligned[1]).abs() < 0.0001);
    }

    #[test]
    fn shift_range_selection_and_layer_reorder_are_applied_and_undoable() {
        let mut state = blank_state();
        for name in ["One", "Two", "Three"] {
            state.add_layer(LayerKind::Shape, name, "Rectangle", Color32::WHITE);
        }
        let ordered_ids = state
            .active_layers()
            .iter()
            .map(|layer| layer.id.clone())
            .collect::<Vec<_>>();
        state.select_layer(Some(ordered_ids[0].clone()));
        state.select_layer_range(&ordered_ids, &ordered_ids[2]);
        assert_eq!(state.selected_ids, ordered_ids);
        assert_eq!(
            state.selected_layer.as_deref(),
            Some(ordered_ids[2].as_str())
        );

        let previous_order = ordered_ids.clone();
        let history_len = state.undo_stack.len();
        assert!(state.reorder_active_layer(&ordered_ids[0], ordered_ids.len()));
        let reordered = state
            .active_layers()
            .iter()
            .map(|layer| layer.id.clone())
            .collect::<Vec<_>>();
        assert_eq!(reordered.last(), previous_order.first());
        assert_eq!(state.undo_stack.len(), history_len + 1);
        assert_eq!(state.selected_ids, previous_order);

        state.undo();
        assert_eq!(
            state
                .active_layers()
                .iter()
                .map(|layer| layer.id.clone())
                .collect::<Vec<_>>(),
            previous_order
        );
        assert_eq!(state.selected_ids.len(), 3);
    }

    #[test]
    fn delete_and_ungroup_keep_nested_selection_safe() {
        let mut state = blank_state();
        state.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::WHITE);
        let first = state.selected_layer.clone().unwrap();
        state.add_layer(LayerKind::Shape, "Circle", "Circle", Color32::WHITE);
        let second = state.selected_layer.clone().unwrap();
        state.selected_ids = vec![first, second];
        assert!(state.create_group_from_selection(GroupMode::Mask));

        assert!(state.ungroup_selected());
        assert_eq!(state.layers.len(), 2);
        assert!(state.layers.iter().all(|layer| !layer.is_group));
        assert_eq!(state.selected_ids.len(), 2);

        state.delete_selected_layers();
        assert!(state.layers.is_empty());
        assert!(state.selected_layer.is_none());
        assert!(state.selected_ids.is_empty());
    }

    #[test]
    fn native_layers_round_trip_in_project_metadata() {
        let mut state = blank_state();
        state.add_layer(LayerKind::Text, "Text", "Text", Color32::WHITE);
        state.playhead_sec = 2.5;
        state.add_marker();
        state.sync_project().unwrap();

        let reopened = EditorState::new(state.project, None);
        assert_eq!(reopened.layers.len(), 1);
        assert_eq!(reopened.layers[0].kind, LayerKind::Text);
        assert_eq!(reopened.layers[0].name, "Text 1");
        assert_eq!(reopened.markers, vec![2.5]);
        assert_eq!(reopened.playhead_sec, 2.5);
    }

    #[test]
    fn older_layer_metadata_receives_editing_defaults() {
        let layer = Layer::new(
            "Shape 1".to_owned(),
            LayerKind::Shape,
            "Rectangle",
            Color32::WHITE,
            0.0,
            16.0,
        );
        let mut serialized = serde_json::to_value(layer).unwrap();
        let object = serialized.as_object_mut().unwrap();
        for field in [
            "fill_mode",
            "gradient_type",
            "gradient_angle",
            "gradient_stops",
            "active_gradient_stop",
            "fill_media_source",
            "fill_media_name",
            "fill_media_fit",
            "blend_mode",
            "opacity_keyframes",
            "opacity_easing",
            "stroke_color",
            "stroke_enabled",
            "stroke_width",
            "stroke_cap",
            "stroke_join",
            "stroke_start",
            "stroke_end",
            "border_added",
            "border_enabled",
            "border_color",
            "border_width",
            "border_position",
            "border_shadow_keyframes",
            "border_shadow_easing",
            "shadow_enabled",
            "shadow_color",
            "shadow_size",
            "shadow_alpha",
            "speed",
            "volume",
            "muted_audio",
            "z",
            "skew_x",
            "skew_y",
            "aspect_lock",
            "transform_keyframes",
            "transform_easing",
            "speed_keyframes",
            "speed_easing",
            "volume_keyframes",
            "volume_easing",
            "is_group",
            "group_mode",
            "children",
        ] {
            object.remove(field);
        }
        let restored: Layer = serde_json::from_value(serialized).unwrap();
        assert!(!restored.is_group);
        assert_eq!(restored.group_mode, GroupMode::Normal);
        assert!(restored.children.is_empty());
        assert_eq!(restored.fill_mode, FillMode::Solid);
        assert_eq!(restored.gradient_type, GradientType::Linear);
        assert_eq!(restored.gradient_angle, 135.0);
        assert_eq!(restored.gradient_stops[0].color, [0, 0, 0, 255]);
        assert_eq!(restored.fill_media_fit, FillMediaFit::Cover);
        assert_eq!(restored.blend_mode, BlendMode::Normal);
        assert!(restored.opacity_keyframes.is_empty());
        assert_eq!(restored.opacity_easing, BorderShadowEasing::Linear);
        assert_eq!(restored.stroke_cap, StrokeCap::Round);
        assert_eq!(restored.stroke_join, StrokeJoin::Bevel);
        assert_eq!(restored.stroke_start, 0.0);
        assert_eq!(restored.stroke_end, 100.0);
        assert!(!restored.border_added);
        assert!(restored.border_enabled);
        assert_eq!(restored.border_color, [0, 242, 169, 255]);
        assert_eq!(restored.border_position, BorderPosition::Inside);
        assert!(restored.border_shadow_keyframes.is_empty());
        assert_eq!(restored.border_shadow_easing, BorderShadowEasing::Linear);
        assert_eq!(restored.speed, 1.0);
        assert_eq!(restored.volume, 100.0);
        assert_eq!(restored.z, 0.0);
        assert_eq!(restored.skew_x, 0.0);
        assert_eq!(restored.skew_y, 0.0);
        assert!(restored.aspect_lock);
        assert!(restored.transform_keyframes.is_empty());
        assert_eq!(restored.transform_easing, BorderShadowEasing::Linear);
        assert!(restored.speed_keyframes.is_empty());
        assert_eq!(restored.speed_easing, BorderShadowEasing::Linear);
        assert!(restored.volume_keyframes.is_empty());
        assert_eq!(restored.volume_easing, BorderShadowEasing::Linear);
    }

    #[test]
    fn transform_keyframes_round_trip_with_shape_and_easing() {
        let mut layer = Layer::new(
            "Shape 1".to_owned(),
            LayerKind::Shape,
            "Rectangle",
            Color32::WHITE,
            0.0,
            16.0,
        );
        layer.z = 24.0;
        layer.skew_x = 12.0;
        layer.scale = [0.4, 0.4];
        layer.transform_easing = BorderShadowEasing::EaseOut;
        layer.transform_keyframes.push(TransformKeyframe {
            channel: Default::default(),
            curve: None,
            time_sec: 1.5,
            shape: "Circle".to_owned(),
            position: [0.3, 0.7],
            z: 24.0,
            scale: [0.4, 0.4],
            rotation: 30.0,
            rotation_x: 0.0,
            rotation_y: 0.0,
            skew_x: 12.0,
            skew_y: -8.0,
            aspect_lock: false,
        });

        let encoded = serde_json::to_value(&layer).unwrap();
        let decoded: Layer = serde_json::from_value(encoded).unwrap();

        assert_eq!(decoded.transform_easing, BorderShadowEasing::EaseOut);
        assert_eq!(decoded.transform_keyframes, layer.transform_keyframes);
        assert_eq!(decoded.z, 24.0);
        assert_eq!(decoded.skew_x, 12.0);
        assert!(decoded.aspect_lock);
    }

    #[test]
    fn blend_modes_keep_existing_ids_and_support_html_kebab_case_values() {
        for (mode, serialized) in [
            (BlendMode::Normal, "normal"),
            (BlendMode::Screen, "screen"),
            (BlendMode::SoftLight, "soft-light"),
            (BlendMode::DarkerColor, "darker-color"),
            (BlendMode::LinearDodge, "linear-dodge"),
            (BlendMode::Luminance, "luminance"),
            (BlendMode::Exclude, "exclude"),
        ] {
            let value = serde_json::to_value(mode).unwrap();
            assert_eq!(value, serialized);
            assert_eq!(serde_json::from_value::<BlendMode>(value).unwrap(), mode);
        }
        assert_eq!(
            serde_json::from_str::<BlendMode>(r#""soft_light""#).unwrap(),
            BlendMode::SoftLight
        );
    }

    #[test]
    fn gradient_and_media_fills_round_trip_in_layer_metadata() {
        let mut layer = Layer::new(
            "Shape 1".to_owned(),
            LayerKind::Shape,
            "Rectangle",
            Color32::WHITE,
            0.0,
            16.0,
        );
        layer.fill_mode = FillMode::Gradient;
        layer.gradient_type = GradientType::Sweep;
        layer.gradient_angle = 212.0;
        layer.gradient_stops[0] = GradientStop {
            position: 18.0,
            color: [12, 34, 56, 255],
        };
        layer.gradient_stops[1] = GradientStop {
            position: 82.0,
            color: [210, 180, 90, 255],
        };
        layer.active_gradient_stop = 1;
        layer.fill_mode = FillMode::Media;
        layer.fill_media_source = Some("builtin:Cyber Grid".into());
        layer.fill_media_name = Some("Cyber Grid".to_owned());
        layer.fill_media_fit = FillMediaFit::Contain;
        layer.stroke_cap = StrokeCap::Square;
        layer.stroke_join = StrokeJoin::Miter;
        layer.stroke_start = 13.0;
        layer.stroke_end = 91.0;
        layer.border_added = true;
        layer.border_enabled = false;
        layer.border_color = [255, 40, 100, 255];
        layer.border_width = 8.0;
        layer.border_position = BorderPosition::Outside;
        layer.border_shadow_keyframes.push(BorderShadowKeyframe {
            time_sec: 1.25,
            tab: BorderShadowTab::Border,
        });
        layer.border_shadow_easing = BorderShadowEasing::EaseInOut;

        let encoded = serde_json::to_value(&layer).unwrap();
        let decoded: Layer = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded.fill_mode, FillMode::Media);
        assert_eq!(decoded.gradient_type, GradientType::Sweep);
        assert_eq!(decoded.gradient_angle, 212.0);
        assert_eq!(decoded.gradient_stops[0].position, 18.0);
        assert_eq!(decoded.gradient_stops[1].color, [210, 180, 90, 255]);
        assert_eq!(decoded.active_gradient_stop, 1);
        assert_eq!(
            decoded.fill_media_source.as_deref(),
            Some("builtin:Cyber Grid")
        );
        assert_eq!(decoded.fill_media_fit, FillMediaFit::Contain);
        assert_eq!(decoded.stroke_cap, StrokeCap::Square);
        assert_eq!(decoded.stroke_join, StrokeJoin::Miter);
        assert_eq!(decoded.stroke_start, 13.0);
        assert_eq!(decoded.stroke_end, 91.0);
        assert!(decoded.border_added);
        assert!(!decoded.border_enabled);
        assert_eq!(decoded.border_color, [255, 40, 100, 255]);
        assert_eq!(decoded.border_width, 8.0);
        assert_eq!(decoded.border_position, BorderPosition::Outside);
        assert_eq!(
            decoded.border_shadow_keyframes,
            vec![BorderShadowKeyframe {
                time_sec: 1.25,
                tab: BorderShadowTab::Border
            }]
        );
        assert_eq!(decoded.border_shadow_easing, BorderShadowEasing::EaseInOut);
    }

    #[test]
    fn preview_quality_presets_map_to_distinct_render_scales_and_cycle() {
        assert_eq!(preview_quality_name(PREVIEW_QUALITY_AUTO), "Auto");
        assert_eq!(preview_quality_scale(PREVIEW_QUALITY_AUTO, true), 0.5);
        assert_eq!(preview_quality_scale(PREVIEW_QUALITY_AUTO, false), 1.0);
        assert_eq!(preview_quality_scale(f32::NAN, true), 0.5);
        for (setting, name, scale) in [
            (1.0, "Full", 1.0),
            (0.75, "3/4", 0.75),
            (0.5, "1/2", 0.5),
            (0.25, "1/4", 0.25),
        ] {
            assert_eq!(preview_quality_name(setting), name);
            assert_eq!(preview_quality_scale(setting, true), scale);
            assert_eq!(preview_quality_scale(setting, false), scale);
        }
        let mut quality = PREVIEW_QUALITY_AUTO;
        let mut seen = Vec::new();
        for _ in 0..5 {
            quality = next_preview_quality(quality);
            seen.push(quality);
        }
        assert_eq!(seen, vec![1.0, 0.75, 0.5, 0.25, PREVIEW_QUALITY_AUTO]);
        assert_eq!(next_preview_quality(PREVIEW_QUALITY_AUTO), 1.0);
        let mut s = blank_state();
        s.preview_quality = PREVIEW_QUALITY_AUTO;
        s.playing = true;
        assert_eq!(s.effective_preview_scale(), 0.5);
        s.playing = false;
        assert_eq!(s.effective_preview_scale(), 1.0);
        s.preview_quality = 0.25;
        assert_eq!(s.effective_preview_scale(), 0.25);
    }

    #[test]
    fn motion_blur_metadata_clamps_and_round_trips_through_project() {
        use std::collections::BTreeMap;
        let mut metadata = BTreeMap::new();
        assert_eq!(motion_blur_samples_from_metadata(&metadata), 1);
        for (value, expect) in [
            (serde_json::json!(1), 1),
            (serde_json::json!(6), 6),
            (serde_json::json!(16), 16),
            (serde_json::json!(99), 16),
            (serde_json::json!(0), 1),
            (serde_json::json!(-4), 1),
            (serde_json::json!(4.4), 4),
            (serde_json::json!(100.0), 16),
            (serde_json::json!("6"), 1),
            (serde_json::json!(null), 1),
        ] {
            metadata.insert(MOTION_BLUR_METADATA_KEY.into(), value);
            assert_eq!(motion_blur_samples_from_metadata(&metadata), expect);
        }
        let mut s = blank_state();
        s.set_motion_blur_samples(0);
        assert_eq!(s.motion_blur_samples, 1);
        assert_eq!(
            s.project.metadata[MOTION_BLUR_METADATA_KEY],
            serde_json::json!(1)
        );
        s.set_motion_blur_samples(99);
        assert_eq!(s.motion_blur_samples, MAX_MOTION_BLUR_SAMPLES);
        assert!(s.dirty);
        s.sync_project().unwrap();
        let reopened = EditorState::new(s.project.clone(), None);
        assert_eq!(reopened.motion_blur_samples, MAX_MOTION_BLUR_SAMPLES);
        s.set_motion_blur_samples(8);
        s.sync_project().unwrap();
        let reopened = EditorState::new(
            serde_json::from_slice(&serde_json::to_vec(&s.project).unwrap()).unwrap(),
            None,
        );
        assert_eq!(reopened.motion_blur_samples, 8);
    }
}
