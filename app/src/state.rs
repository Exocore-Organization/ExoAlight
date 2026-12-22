use eframe::egui::Color32;
use exoalign_shared::effects::EffectCatalog;
use exoalign_shared::project::{Effect, MediaRef, Project, Track};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use web_time::{SystemTime, UNIX_EPOCH};

#[cfg(target_arch = "wasm32")]
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const LAYERS_METADATA_KEY: &str = "exoalign.editor.layers";
const MARKERS_METADATA_KEY: &str = "exoalign.editor.markers";
const PLAYHEAD_METADATA_KEY: &str = "exoalign.editor.playhead_frame";
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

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
    pub visible: bool,
    pub start_sec: f32,
    pub end_sec: f32,
    /// Normalized center position within the composition.
    pub position: [f32; 2],
    pub scale: [f32; 2],
    pub rotation: f32,
    pub opacity: f32,
    #[serde(default)]
    pub opacity_keyframes: Vec<OpacityKeyframe>,
    #[serde(default)]
    pub opacity_easing: BorderShadowEasing,
    pub color: [u8; 4],
    pub shape: String,
    pub text: String,
    pub effects: Vec<Effect>,
    pub strokes: Vec<LayerStroke>,
    #[serde(default)]
    pub source: Option<String>,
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
    pub fill_media_source: Option<String>,
    #[serde(default)]
    pub fill_media_name: Option<String>,
    #[serde(default)]
    pub fill_media_fit: FillMediaFit,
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
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default)]
    pub muted_audio: bool,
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

impl Layer {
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
            visible: true,
            start_sec: playhead,
            end_sec: duration.max(playhead + 1.0),
            position: [0.5, 0.5],
            scale: [0.32, 0.32],
            rotation: 0.0,
            opacity: 1.0,
            opacity_keyframes: Vec::new(),
            opacity_easing: BorderShadowEasing::Linear,
            color: [color.r(), color.g(), color.b(), color.a()],
            shape: shape.into(),
            text: "Text".to_owned(),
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
            volume: 100.0,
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
    pub layers: Vec<Layer>,
    pub selected_layer: Option<String>,
    pub inspector_open: bool,
    pub tab: InspectorTab,
    pub media: Vec<MediaRef>,
    pub tracks: Vec<Track>,
    pub image_previews: HashMap<String, (eframe::egui::TextureHandle, [u32; 2])>,
    pub markers: Vec<f32>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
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
    Blur,
    Add,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AddSubTab {
    #[default]
    Shape,
    Object,
    Text,
    Media,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DrawTool {
    #[default]
    Pencil,
    Brush,
    Eraser,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ProjectPage {
    #[default]
    Home,
    Projects,
    Templates,
    Tutorials,
    Editor,
}

pub struct EditorState {
    pub project: Project,
    #[cfg(not(target_arch = "wasm32"))]
    pub project_path: Option<PathBuf>,
    pub layers: Vec<Layer>,
    pub image_previews: HashMap<String, (eframe::egui::TextureHandle, [u32; 2])>,
    pub markers: Vec<f32>,
    pub selected_layer: Option<String>,
    pub undo_stack: Vec<EditorSnapshot>,
    pub redo_stack: Vec<EditorSnapshot>,
    pub timeline_drag_start: Option<(String, f32, f32)>,
    pub effect_catalog: Option<EffectCatalog>,
    pub effect_search: String,
    pub playhead_sec: f32,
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
    pub border_shadow_tab: BorderShadowTab,
    pub border_shadow_curve_open: bool,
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
    #[cfg(target_arch = "wasm32")]
    pub pending_image_import: Rc<RefCell<Option<Result<(String, String, Vec<u8>), String>>>>,
    #[cfg(target_arch = "wasm32")]
    pub image_import_pending: Rc<Cell<bool>>,
    #[cfg(target_arch = "wasm32")]
    pub pending_fill_import: Rc<RefCell<Option<Result<(String, String, Vec<u8>), String>>>>,
    #[cfg(target_arch = "wasm32")]
    pub fill_import_pending: Rc<Cell<bool>>,
}

impl EditorState {
    pub fn new(project: Project, project_path: Option<PathBuf>) -> Self {
        #[cfg(target_arch = "wasm32")]
        let _ = project_path;
        let duration_sec = seconds_for_project(&project).max(16.0);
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
            Some(value) => match serde_json::from_value::<Vec<Layer>>(value.clone()) {
                Ok(layers) => (layers, None),
                Err(error) => (
                    layers_from_project_tracks(&project),
                    Some(format!("Editor layer metadata is invalid: {error}")),
                ),
            },
            None => (layers_from_project_tracks(&project), None),
        };
        let markers = match project.metadata.get(MARKERS_METADATA_KEY) {
            Some(value) => match serde_json::from_value::<Vec<f32>>(value.clone()) {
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
        let effect_dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/assets/effects");
        let effect_catalog = match EffectCatalog::load(&effect_dir) {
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
        Self {
            project,
            #[cfg(not(target_arch = "wasm32"))]
            project_path,
            layers,
            image_previews: HashMap::new(),
            markers,
            selected_layer: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            timeline_drag_start: None,
            effect_catalog,
            effect_search: String::new(),
            playhead_sec,
            duration_sec,
            playing: false,
            looping: true,
            show_grid: true,
            camera_view: true,
            zoom_pct: 100,
            inspector_open: false,
            tab: InspectorTab::LayerActions,
            add_tab: AddSubTab::Shape,
            blending_open_group: None,
            blending_curve_open: false,
            border_shadow_tab: BorderShadowTab::Stroke,
            border_shadow_curve_open: true,
            stroke_trim_target: StrokeTrimTarget::None,
            draw_tool: DrawTool::Pencil,
            brush_size: 5.0,
            brush_color: Color32::from_rgb(0, 200, 150),
            fov: 60.0,
            camera_distance: 935.0,
            focus_blur: true,
            focus_distance: 935.0,
            depth_of_field: 94.0,
            blur_strength: 2.0,
            status: metadata_warning,
            dirty: false,
            #[cfg(target_arch = "wasm32")]
            pending_image_import: Rc::new(RefCell::new(None)),
            #[cfg(target_arch = "wasm32")]
            image_import_pending: Rc::new(Cell::new(false)),
            #[cfg(target_arch = "wasm32")]
            pending_fill_import: Rc::new(RefCell::new(None)),
            #[cfg(target_arch = "wasm32")]
            fill_import_pending: Rc::new(Cell::new(false)),
        }
    }

    pub fn snapshot(&self) -> EditorSnapshot {
        EditorSnapshot {
            layers: self.layers.clone(),
            selected_layer: self.selected_layer.clone(),
            inspector_open: self.inspector_open,
            tab: self.tab,
            media: self.project.media.clone(),
            tracks: self.project.tracks.clone(),
            image_previews: self.image_previews.clone(),
            markers: self.markers.clone(),
        }
    }

    pub fn record_history(&mut self) {
        self.record_snapshot(self.snapshot());
    }

    pub fn record_snapshot(&mut self, snapshot: EditorSnapshot) {
        self.undo_stack.push(snapshot);
        self.undo_stack.truncate(80);
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) {
        let Some(snapshot) = self.undo_stack.pop() else {
            self.status = Some("Nothing to undo".into());
            return;
        };
        self.redo_stack.push(self.snapshot());
        self.layers = snapshot.layers;
        self.selected_layer = snapshot.selected_layer;
        self.inspector_open = snapshot.inspector_open;
        self.tab = snapshot.tab;
        self.project.media = snapshot.media;
        self.project.tracks = snapshot.tracks;
        self.image_previews = snapshot.image_previews;
        self.markers = snapshot.markers;
        self.dirty = true;
        self.status = Some("Undo".into());
    }

    pub fn redo(&mut self) {
        let Some(snapshot) = self.redo_stack.pop() else {
            self.status = Some("Nothing to redo".into());
            return;
        };
        self.undo_stack.push(self.snapshot());
        self.layers = snapshot.layers;
        self.selected_layer = snapshot.selected_layer;
        self.inspector_open = snapshot.inspector_open;
        self.tab = snapshot.tab;
        self.project.media = snapshot.media;
        self.project.tracks = snapshot.tracks;
        self.image_previews = snapshot.image_previews;
        self.markers = snapshot.markers;
        self.dirty = true;
        self.status = Some("Redo".into());
    }

    pub fn selected(&self) -> Option<&Layer> {
        self.layers
            .iter()
            .find(|layer| Some(layer.id.as_str()) == self.selected_layer.as_deref())
    }

    pub fn selected_mut(&mut self) -> Option<&mut Layer> {
        self.layers
            .iter_mut()
            .find(|layer| Some(layer.id.as_str()) == self.selected_layer.as_deref())
    }

    pub fn add_layer(&mut self, kind: LayerKind, label: &str, shape: &str, color: Color32) {
        self.record_history();
        let count = self
            .layers
            .iter()
            .filter(|layer| layer.name.starts_with(label))
            .count();
        let layer = Layer::new(
            format!("{label} {}", count + 1),
            kind,
            shape,
            color,
            self.playhead_sec,
            self.duration_sec,
        );
        self.selected_layer = Some(layer.id.clone());
        self.layers.insert(0, layer);
        self.inspector_open = true;
        self.tab = InspectorTab::LayerActions;
        self.dirty = true;
        self.status = Some(format!("{label} added"));
    }

    pub fn add_marker(&mut self) {
        self.record_history();
        self.markers.push(self.playhead_sec);
        self.markers.sort_by(|left, right| left.total_cmp(right));
        self.dirty = true;
        self.status = Some("Marker added at playhead".into());
    }

    pub fn duplicate_selected(&mut self) {
        let Some(mut layer) = self.selected().cloned() else {
            self.status = Some("Select a layer to duplicate".into());
            return;
        };
        self.record_history();
        let source_id = layer.id.clone();
        let mut media_track = if layer.kind == LayerKind::Media {
            self.project
                .tracks
                .iter()
                .find(|track| track.id == source_id)
                .cloned()
        } else {
            None
        };
        layer.id = unique_id("layer");
        layer.name = format!("{} Copy", layer.name);
        layer.position[0] = (layer.position[0] + 0.04).clamp(0.0, 1.0);
        layer.position[1] = (layer.position[1] + 0.04).clamp(0.0, 1.0);
        if let Some(track) = &mut media_track {
            track.id = layer.id.clone();
            track.name = layer.name.clone();
            for clip in &mut track.clips {
                clip.id = unique_id("clip");
            }
            self.project.tracks.push(track.clone());
        }
        if let Some((texture, dimensions)) = self.image_previews.get(&source_id).cloned() {
            self.image_previews
                .insert(layer.id.clone(), (texture, dimensions));
        }
        self.selected_layer = Some(layer.id.clone());
        self.layers.insert(0, layer);
        self.dirty = true;
        self.status = Some("Layer duplicated".into());
    }

    pub fn delete_selected(&mut self) {
        let Some(id) = self.selected_layer.clone() else {
            self.status = Some("Select a layer to delete".into());
            return;
        };
        self.record_history();
        self.layers.retain(|layer| layer.id != id);
        self.project.tracks.retain(|track| track.id != id);
        let referenced_media = self
            .project
            .tracks
            .iter()
            .flat_map(|track| track.clips.iter().map(|clip| clip.media_id.as_str()))
            .collect::<std::collections::HashSet<_>>();
        self.project
            .media
            .retain(|media| referenced_media.contains(media.id.as_str()));
        self.image_previews.remove(&id);
        self.selected_layer = self.layers.first().map(|layer| layer.id.clone());
        self.inspector_open = self.selected_layer.is_some();
        self.tab = InspectorTab::LayerActions;
        self.dirty = true;
        self.status = Some("Layer deleted".into());
    }

    pub fn split_at_playhead(&mut self) {
        let Some(index) = self
            .layers
            .iter()
            .position(|layer| Some(layer.id.as_str()) == self.selected_layer.as_deref())
        else {
            self.status = Some("Select a layer to split".into());
            return;
        };
        let start = self.layers[index].start_sec;
        let end = self.layers[index].end_sec;
        if self.playhead_sec <= start || self.playhead_sec >= end {
            self.status = Some("Place the playhead inside the selected layer".into());
            return;
        }
        self.record_history();
        let source_id = self.layers[index].id.clone();
        let media_preview = self.image_previews.get(&source_id).cloned();
        let mut media_track = if self.layers[index].kind == LayerKind::Media {
            self.project
                .tracks
                .iter()
                .find(|track| track.id == source_id)
                .cloned()
        } else {
            None
        };
        let mut right = self.layers[index].clone();
        right.id = unique_id("layer");
        right.name = format!("{} 2", right.name);
        right.start_sec = self.playhead_sec;
        self.layers[index].end_sec = self.playhead_sec;
        if let Some(track) = &mut media_track {
            track.id = right.id.clone();
            track.name = right.name.clone();
            track.clips.truncate(1);
            if let Some(clip) = track.clips.first_mut() {
                clip.id = unique_id("clip");
            }
            self.project.tracks.push(track.clone());
        }
        if let Some(preview) = media_preview {
            self.image_previews.insert(right.id.clone(), preview);
        }
        self.selected_layer = Some(right.id.clone());
        self.layers.insert(index, right);
        self.dirty = true;
        self.status = Some("Layer split at playhead".into());
    }

    pub fn trim_selected_to_playhead(&mut self, trim_start: bool) {
        let Some(layer) = self.selected() else {
            self.status = Some("Select a layer to trim".into());
            return;
        };
        if self.playhead_sec <= layer.start_sec || self.playhead_sec >= layer.end_sec {
            self.status = Some("Place the playhead inside the selected layer".into());
            return;
        }
        self.record_history();
        let playhead_sec = self.playhead_sec;
        if let Some(layer) = self.selected_mut() {
            if trim_start {
                layer.start_sec = playhead_sec;
            } else {
                layer.end_sec = playhead_sec;
            }
        }
        self.dirty = true;
        self.status = Some(
            if trim_start {
                "Trimmed layer start"
            } else {
                "Trimmed layer end"
            }
            .into(),
        );
    }

    pub fn sync_project(&mut self) -> Result<(), String> {
        let layers = serde_json::to_value(&self.layers).map_err(|error| error.to_string())?;
        let fps = self.project.frame_rate.numerator.max(1) as f64
            / self.project.frame_rate.denominator.max(1) as f64;
        for layer in self
            .layers
            .iter()
            .filter(|layer| layer.kind == LayerKind::Media)
        {
            if let Some(track) = self
                .project
                .tracks
                .iter_mut()
                .find(|track| track.id == layer.id)
            {
                track.hidden = !layer.visible;
                track.muted = layer.muted_audio || layer.volume <= 0.0;
                if let Some(clip) = track.clips.first_mut() {
                    clip.start_frame = (layer.start_sec.max(0.0) as f64 * fps).round() as u64;
                    clip.duration_frames = ((layer.end_sec - layer.start_sec).max(0.0) as f64 * fps)
                        .round()
                        .max(1.0) as u64;
                    clip.playback_speed = exoalign_shared::project::Rational {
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
        self.project.duration_frames = (self.duration_sec.max(1.0) as f64 * fps).ceil() as u64;
        let playhead_frame = (self.playhead_sec.max(0.0) as f64 * fps).round() as u64;
        self.project.metadata.insert(
            PLAYHEAD_METADATA_KEY.to_owned(),
            serde_json::Value::from(playhead_frame.min(self.project.duration_frames)),
        );
        Ok(())
    }

    pub fn timecode(&self) -> String {
        let fps = (self.project.frame_rate.numerator.max(1) as f32
            / self.project.frame_rate.denominator.max(1) as f32)
            .round()
            .max(1.0);
        let whole_seconds = self.playhead_sec.floor() as u64;
        let frames = ((self.playhead_sec - whole_seconds as f32) * fps).floor() as u64;
        format!(
            "{:02}:{:02}:{:02}",
            whole_seconds / 60,
            whole_seconds % 60,
            frames
        )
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
        layer.source = project
            .media
            .iter()
            .find(|media| media.id == clip.media_id)
            .map(|media: &MediaRef| media.uri.clone());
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
    use exoalign_shared::project::FrameRate;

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
    fn new_project_has_no_layers_and_layer_edits_undo_and_redo() {
        let mut state = blank_state();
        assert!(state.layers.is_empty());
        assert!(state.selected_layer.is_none());
        assert!(!state.inspector_open);
        assert_eq!(state.tab, InspectorTab::LayerActions);
        assert!(state.border_shadow_curve_open);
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
        ] {
            object.remove(field);
        }
        let restored: Layer = serde_json::from_value(serialized).unwrap();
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
        layer.fill_media_source = Some("builtin:Cyber Grid".to_owned());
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
}
