use exoalign_shared::effects::EffectDefinition;
use exoalign_shared::project::{FrameRate, Project};
use exoalign_shared::storage::{load_project, save_project};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::UNIX_EPOCH;

const DEFAULT_PORT: u16 = 20343;
const MAX_BODY: usize = 64 * 1024 * 1024;
const LAYERS_KEY: &str = "exoalign.editor.layers";
const PLAYHEAD_KEY: &str = "exoalign.editor.playhead_frame";
const WEB_INDEX: &str = r#"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>ExoAlight Motion Editor</title>
    <style>
      html,
      body {
        width: 100%;
        height: 100%;
        margin: 0;
        overflow: hidden;
      }

      canvas {
        display: block;
        width: 100%;
        height: 100%;
      }

      #startup-error {
        position: fixed;
        inset: 1rem;
        overflow: auto;
        color: #fff;
        background: #241719;
        padding: 1rem;
        white-space: pre-wrap;
      }
    </style>
  </head>
  <body>
    <canvas id="canvas"></canvas>
    <pre id="startup-error" hidden></pre>
    <script type="module">
      import init, { WebHandle } from "./pkg/exoalign_app.js";

      try {
        const wasmUrl = new URL("./pkg/exoalign_app_bg.wasm", import.meta.url);
        const wasmResponse = await fetch(wasmUrl, { cache: "no-store" });
        if (!wasmResponse.ok) {
          throw new Error(`Could not load the Rust editor module: ${wasmResponse.status}`);
        }
        await init({ module_or_path: wasmResponse });
        const app = new WebHandle();
        await app.start(document.getElementById("canvas"));
        window.addEventListener("pagehide", () => app.destroy(), { once: true });
      } catch (error) {
        const message = document.getElementById("startup-error");
        message.textContent = `Could not start the Rust editor: ${error}`;
        message.hidden = false;
      }
    </script>
  </body>
</html>
"#;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn root() -> PathBuf {
    env::var_os("EXOALIGN_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/assets"))
}

fn web_root() -> PathBuf {
    env::var_os("EXOALIGHT_WEB_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app/web"))
}

fn project_path() -> PathBuf {
    env::var_os("EXOALIGHT_PROJECT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join("exoalight-active-project.json"))
}

fn projects_dir() -> PathBuf {
    env::var_os("EXOALIGHT_PROJECTS_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .map(|path| path.join("exoalight/projects"))
        })
        .or_else(|| {
            env::var_os("HOME")
                .or_else(|| env::var_os("USERPROFILE"))
                .map(PathBuf::from)
                .map(|path| path.join(".local/share/exoalight/projects"))
        })
        .unwrap_or_else(|| env::temp_dir().join("exoalight-projects"))
}

fn project_file_path(id: &str) -> Result<PathBuf, String> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("invalid project id".into());
    }
    Ok(projects_dir().join(format!("{id}.exoalign")))
}

fn new_id(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    )
}

pub(crate) fn active_project() -> Result<Project, String> {
    let path = project_path();
    if path.exists() {
        return load_project(&path).map_err(|error| error.to_string());
    }
    let mut project = Project::new(
        new_id("project"),
        "Untitled Project",
        1920,
        1080,
        FrameRate {
            numerator: 30,
            denominator: 1,
        },
    );
    project.duration_frames = 30 * 16;
    save_project(&path, &project).map_err(|error| error.to_string())?;
    Ok(project)
}

pub(crate) fn store_project(project: &Project) -> Result<(), String> {
    project
        .validate()
        .map_err(|error| format!("invalid project: {error:?}"))?;
    let active_path = project_path();
    let library_path = project_file_path(&project.id).ok();
    if let Some(path) = library_path.filter(|path| path.is_file() && *path != active_path) {
        save_project(&path, project).map_err(|error| error.to_string())?;
    }
    save_project(&active_path, project).map_err(|error| error.to_string())
}

fn ensure_active_project_in_library() -> Result<Project, String> {
    let mut project = active_project()?;
    let existing_path = project_file_path(&project.id);
    if let Ok(path) = &existing_path {
        if path.is_file() {
            let existing = load_project(path).map_err(|error| error.to_string())?;
            if existing.id == project.id {
                return Ok(project);
            }
        }
    }
    project.id = new_id("project");
    let path = project_file_path(&project.id)?;
    save_project(&path, &project).map_err(|error| error.to_string())?;
    save_project(&project_path(), &project).map_err(|error| error.to_string())?;
    Ok(project)
}

fn project_summary(project: &Project, path: &Path, active_id: &str, shared_session: bool) -> Value {
    let updated = fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs());
    json!({
        "id": project.id,
        "title": project.title,
        "width": project.width,
        "height": project.height,
        "frame_rate": project.frame_rate,
        "updated": updated,
        "active": project.id == active_id,
        "shared_session": shared_session
    })
}

pub(crate) fn list_projects() -> Result<Value, String> {
    let active = active_project()?;
    let directory = projects_dir();
    fs::create_dir_all(&directory).map_err(|error| {
        format!(
            "cannot create project library {}: {error}",
            directory.display()
        )
    })?;
    let mut projects = Vec::new();
    for entry in fs::read_dir(&directory).map_err(|error| {
        format!(
            "cannot read project library {}: {error}",
            directory.display()
        )
    })? {
        let entry = entry.map_err(|error| error.to_string())?;
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if !file_type.is_file()
            || entry
                .path()
                .extension()
                .and_then(|extension| extension.to_str())
                != Some("exoalign")
        {
            continue;
        }
        let project = load_project(&entry.path())
            .map_err(|error| format!("{}: {error}", entry.path().display()))?;
        projects.push(project_summary(&project, &entry.path(), &active.id, false));
    }
    if !projects.iter().any(|entry| entry["id"] == active.id) {
        projects.push(project_summary(&active, &project_path(), &active.id, true));
    }
    projects.sort_by(|left, right| {
        right["updated"]
            .as_u64()
            .cmp(&left["updated"].as_u64())
            .then_with(|| {
                left["title"]
                    .as_str()
                    .unwrap_or_default()
                    .cmp(right["title"].as_str().unwrap_or_default())
            })
    });
    Ok(json!({"active_project_id":active.id,"projects":projects}))
}

pub(crate) fn create_project(args: &Value) -> Result<Project, String> {
    ensure_active_project_in_library()?;
    let title = args
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .ok_or("project title is required")?;
    let width = args
        .get("width")
        .and_then(Value::as_u64)
        .filter(|width| (64..=8192).contains(width))
        .ok_or("project width must be between 64 and 8192")? as u32;
    let height = args
        .get("height")
        .and_then(Value::as_u64)
        .filter(|height| (64..=8192).contains(height))
        .ok_or("project height must be between 64 and 8192")? as u32;
    let fps = args
        .get("fps")
        .and_then(Value::as_u64)
        .filter(|fps| (1..=240).contains(fps))
        .ok_or("project frame rate must be between 1 and 240")? as u32;
    let mut project = Project::new(
        new_id("project"),
        title,
        width,
        height,
        FrameRate {
            numerator: fps,
            denominator: 1,
        },
    );
    project.duration_frames = u64::from(fps) * 16;
    let path = project_file_path(&project.id)?;
    save_project(&path, &project).map_err(|error| error.to_string())?;
    store_project(&project)?;
    Ok(project)
}

pub(crate) fn open_project_from_library(id: &str) -> Result<Project, String> {
    ensure_active_project_in_library()?;
    let path = project_file_path(id)?;
    let project = load_project(&path).map_err(|error| format!("cannot open project: {error}"))?;
    if project.id != id {
        return Err("project library entry does not match its id".into());
    }
    store_project(&project)?;
    Ok(project)
}

pub(crate) fn import_project(mut project: Project) -> Result<Project, String> {
    project
        .validate()
        .map_err(|error| format!("invalid project: {error:?}"))?;
    ensure_active_project_in_library()?;
    project.id = new_id("project");
    let path = project_file_path(&project.id)?;
    save_project(&path, &project).map_err(|error| error.to_string())?;
    store_project(&project)?;
    Ok(project)
}

fn tool_catalog() -> Value {
    json!([
        {"name":"assets_list","description":"List installed effect and font assets by category.","inputSchema":{"type":"object","properties":{"category":{"type":"string","enum":["effects","fonts"]},"query":{"type":"string"}},"required":["category"]}},
        {"name":"effect_inspect","description":"Read an installed effect definition by its relative JSON path.","inputSchema":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}},
        {"name":"project_get","description":"Read the active ExoAlight project and its editor layers.","inputSchema":{"type":"object","properties":{}}},
        {"name":"project_set_title","description":"Set the active project title.","inputSchema":{"type":"object","properties":{"title":{"type":"string"}},"required":["title"]}},
        {"name":"layer_add","description":"Create a real editor layer at the current playhead.","inputSchema":{"type":"object","properties":{"kind":{"type":"string","enum":["shape","text","drawing","camera","null","group"]},"name":{"type":"string"},"shape":{"type":"string"},"text":{"type":"string"},"color":{"type":"array","items":{"type":"integer"},"minItems":4,"maxItems":4}},"required":["kind"]}},
        {"name":"layer_update","description":"Update persisted editor layer properties. Supports fill_mode gradient/media settings, stroke cap/join/trim, separate border settings, shadow, and opacity keyframes/easing. Allowed keys: name, shape, text, visible, position, scale, rotation, opacity, opacity_keyframes, opacity_easing, color, fill_mode, gradient_type, gradient_angle, gradient_stops, active_gradient_stop, fill_media_source, fill_media_name, fill_media_fit, blend_mode, stroke_enabled, stroke_color, stroke_width, stroke_cap, stroke_join, stroke_start, stroke_end, border_added, border_enabled, border_color, border_width, border_position, border_shadow_keyframes, border_shadow_easing, shadow_enabled, shadow_color, shadow_size, shadow_alpha, start_sec, end_sec, speed, volume, muted_audio. Numeric values and enums are validated; fill media sources must be built-in patterns or image data URLs.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"},"properties":{"type":"object","description":"Layer properties to update; allowed keys are listed in the tool description."}},"required":["layer_id","properties"]}},
        {"name":"layer_delete","description":"Delete a layer from the active project.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"}},"required":["layer_id"]}},
        {"name":"layer_duplicate","description":"Duplicate a layer with a new ID.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"}},"required":["layer_id"]}},
        {"name":"layer_split","description":"Split a layer at the current playhead.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"},"frame":{"type":"integer"}},"required":["layer_id"]}},
        {"name":"timeline_set_playhead","description":"Set the active project playhead in frames.","inputSchema":{"type":"object","properties":{"frame":{"type":"integer","minimum":0}},"required":["frame"]}},
        {"name":"layer_effect_add","description":"Add an enabled effect to a layer.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"},"effect_type":{"type":"string"},"parameters":{"type":"object"}},"required":["layer_id","effect_type"]}},
        {"name":"layer_effect_remove","description":"Remove an effect from a layer.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"},"effect_id":{"type":"string"}},"required":["layer_id","effect_id"]}}
    ])
}

fn safe_asset_path(relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative);
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return None;
    }
    Some(root().join(path))
}

fn list_assets(args: &Value) -> Result<Value, String> {
    let category = args
        .get("category")
        .and_then(Value::as_str)
        .ok_or("category is required")?;
    if category != "effects" && category != "fonts" {
        return Err("category must be effects or fonts".into());
    }
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let base = root().join(category);
    let mut found = Vec::new();
    let mut todo = vec![base.clone()];
    while let Some(dir) = todo.pop() {
        let entries =
            fs::read_dir(&dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            if kind.is_dir() {
                todo.push(path);
                continue;
            }
            let rel = path
                .strip_prefix(root())
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            if !query.is_empty() && !rel.to_lowercase().contains(&query) {
                continue;
            }
            let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let is_effect_definition = category == "effects"
                && extension == "json"
                && !path.starts_with(root().join("effects/i18n"));
            let is_font =
                category == "fonts" && matches!(extension, "ttf" | "otf" | "woff" | "woff2");
            if is_effect_definition || is_font {
                found.push(rel);
            }
        }
    }
    found.sort();
    Ok(json!({"category":category,"count":found.len(),"assets":found}))
}

fn inspect_effect(args: &Value) -> Result<Value, String> {
    let relative = args
        .get("path")
        .and_then(Value::as_str)
        .ok_or("path is required")?;
    if !relative.starts_with("effects/") || !relative.ends_with(".json") {
        return Err("path must name an effects/*.json file".into());
    }
    let path = safe_asset_path(relative).ok_or("invalid relative path")?;
    let text =
        fs::read_to_string(&path).map_err(|e| format!("cannot read effect definition: {e}"))?;
    let definition: Value =
        serde_json::from_str(&text).map_err(|e| format!("invalid effect JSON: {e}"))?;
    EffectDefinition::parse(definition.clone()).map_err(|e| e.to_string())?;
    Ok(definition)
}

fn layers_mut(project: &mut Project) -> Result<&mut Vec<Value>, String> {
    let value = project
        .metadata
        .entry(LAYERS_KEY.to_owned())
        .or_insert_with(|| json!([]));
    value
        .as_array_mut()
        .ok_or_else(|| "project layer metadata is not an array".to_owned())
}

fn layer_index(layers: &[Value], id: &str) -> Result<usize, String> {
    layers
        .iter()
        .position(|layer| layer.get("id").and_then(Value::as_str) == Some(id))
        .ok_or_else(|| format!("layer not found: {id}"))
}

fn layer_create(args: &Value) -> Result<Value, String> {
    let kind = args
        .get("kind")
        .and_then(Value::as_str)
        .ok_or("kind is required")?;
    if !matches!(
        kind,
        "shape" | "text" | "drawing" | "camera" | "null" | "group"
    ) {
        return Err("unsupported layer kind".into());
    }
    let mut project = active_project()?;
    let fps = project.frame_rate.numerator as f64 / project.frame_rate.denominator as f64;
    let duration = project.duration_frames as f64 / fps;
    let frame = project
        .metadata
        .get(PLAYHEAD_KEY)
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(project.duration_frames.saturating_sub(1));
    let start = frame as f64 / fps;
    let layers = layers_mut(&mut project)?;
    let number = layers
        .iter()
        .filter(|layer| layer.get("kind").and_then(Value::as_str) == Some(kind))
        .count()
        + 1;
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{} {number}", kind[..1].to_uppercase() + &kind[1..]));
    let shape = args
        .get("shape")
        .and_then(Value::as_str)
        .unwrap_or("rectangle");
    let text = args.get("text").and_then(Value::as_str).unwrap_or("Text");
    let color = args
        .get("color")
        .cloned()
        .unwrap_or_else(|| json!([0, 200, 150, 255]));
    let mut layer = json!({
        "id": new_id("layer"), "name": name, "kind": kind, "visible": true,
        "start_sec": start, "end_sec": duration.max(start + 1.0 / fps),
        "position": [0.5, 0.5], "scale": [0.32, 0.32], "rotation": 0.0,
        "opacity": 1.0, "opacity_keyframes": [], "opacity_easing": "linear",
        "color": color, "shape": shape, "text": text,
        "effects": [], "strokes": [], "source": null, "fill_mode": "solid",
        "blend_mode": "normal", "stroke_color": [238, 242, 248, 255],
        "stroke_enabled": false, "stroke_width": 4.0, "shadow_enabled": false,
        "shadow_color": [0, 0, 0, 255], "shadow_size": 4.0, "shadow_alpha": 1.0,
        "speed": 1.0, "volume": 100.0, "muted_audio": false
    });
    layer.as_object_mut().unwrap().extend(
        json!({
            "gradient_type": "linear", "gradient_angle": 135.0,
            "gradient_stops": [
                {"position": 0.0, "color": [0, 0, 0, 255]},
                {"position": 100.0, "color": [255, 255, 255, 255]}
            ],
            "active_gradient_stop": 0, "fill_media_source": null,
            "fill_media_name": null, "fill_media_fit": "cover",
            "stroke_cap": "round", "stroke_join": "bevel",
            "stroke_start": 0.0, "stroke_end": 100.0,
            "border_added": false, "border_enabled": true,
            "border_color": [0, 242, 169, 255], "border_width": 4.0,
            "border_position": "inside", "border_shadow_keyframes": [],
            "border_shadow_easing": "linear"
        })
        .as_object()
        .unwrap()
        .clone(),
    );
    if color.as_array().is_none_or(|value| {
        value.len() != 4
            || value
                .iter()
                .any(|channel| channel.as_u64().is_none_or(|n| n > 255))
    }) {
        return Err("color must contain four integer channels in 0..=255".into());
    }
    let layers = layers_mut(&mut project)?;
    layers.push(layer.clone());
    store_project(&project)?;
    Ok(json!({"layer":layer,"project_id":project.id}))
}

fn valid_rgba(value: &Value) -> bool {
    value.as_array().is_some_and(|channels| {
        channels.len() == 4
            && channels
                .iter()
                .all(|channel| channel.as_u64().is_some_and(|value| value <= 255))
    })
}

fn valid_gradient_stops(value: &Value) -> bool {
    value.as_array().is_some_and(|stops| {
        stops.len() == 2
            && stops.iter().all(|stop| {
                stop.get("position")
                    .and_then(Value::as_f64)
                    .is_some_and(|position| {
                        position.is_finite() && (0.0..=100.0).contains(&position)
                    })
                    && stop.get("color").is_some_and(valid_rgba)
            })
    })
}

fn valid_border_shadow_keyframes(value: &Value) -> bool {
    value.as_array().is_some_and(|keyframes| {
        keyframes.iter().all(|keyframe| {
            keyframe
                .get("time_sec")
                .and_then(Value::as_f64)
                .is_some_and(|time| time.is_finite() && time >= 0.0)
                && keyframe
                    .get("tab")
                    .and_then(Value::as_str)
                    .is_some_and(|tab| matches!(tab, "stroke" | "border" | "shadow"))
        })
    })
}

fn valid_opacity_keyframes(value: &Value) -> bool {
    value.as_array().is_some_and(|keyframes| {
        keyframes.iter().all(|keyframe| {
            keyframe
                .get("time_sec")
                .and_then(Value::as_f64)
                .is_some_and(|time| time.is_finite() && time >= 0.0)
                && keyframe
                    .get("opacity")
                    .and_then(Value::as_f64)
                    .is_some_and(|opacity| opacity.is_finite() && (0.0..=1.0).contains(&opacity))
        })
    })
}

fn layer_update(args: &Value) -> Result<Value, String> {
    let id = args
        .get("layer_id")
        .and_then(Value::as_str)
        .ok_or("layer_id is required")?;
    let properties = args
        .get("properties")
        .and_then(Value::as_object)
        .ok_or("properties must be an object")?;
    if properties.is_empty() {
        return Err("properties cannot be empty".into());
    }
    let mut project = active_project()?;
    let result = {
        let layers = layers_mut(&mut project)?;
        let index = layer_index(layers, id)?;
        let layer = &mut layers[index];
        for (key, value) in properties {
            let number_in = |range: std::ops::RangeInclusive<f64>| {
                value
                    .as_f64()
                    .is_some_and(|number| number.is_finite() && range.contains(&number))
            };
            let valid = match key.as_str() {
                "name" | "shape" | "text" => value.is_string(),
                "visible" | "stroke_enabled" | "border_added" | "border_enabled"
                | "shadow_enabled" | "muted_audio" => value.is_boolean(),
                "opacity" | "shadow_alpha" => number_in(0.0..=1.0),
                "opacity_keyframes" => valid_opacity_keyframes(value),
                "stroke_start" | "stroke_end" => number_in(0.0..=100.0),
                "gradient_angle" => number_in(0.0..=360.0),
                "rotation" => value.as_f64().is_some_and(f64::is_finite),
                "start_sec" | "end_sec" => number_in(0.0..=f64::MAX),
                "stroke_width" | "shadow_size" => number_in(0.0..=40.0),
                "border_width" => number_in(0.0..=30.0),
                "speed" => number_in(0.25..=4.0),
                "volume" => number_in(0.0..=200.0),
                "position" | "scale" => value.as_array().is_some_and(|items| {
                    items.len() == 2
                        && items.iter().all(|item| {
                            item.as_f64().is_some_and(|number| {
                                number.is_finite() && (key != "scale" || number > 0.0)
                            })
                        })
                }),
                "color" | "stroke_color" | "border_color" | "shadow_color" => valid_rgba(value),
                "gradient_stops" => valid_gradient_stops(value),
                "border_shadow_keyframes" => valid_border_shadow_keyframes(value),
                "fill_mode" => value
                    .as_str()
                    .is_some_and(|mode| matches!(mode, "none" | "solid" | "gradient" | "media")),
                "gradient_type" => value
                    .as_str()
                    .is_some_and(|kind| matches!(kind, "linear" | "radial" | "sweep")),
                "active_gradient_stop" => value.as_u64().is_some_and(|stop| stop <= 1),
                "fill_media_source" => {
                    value.is_null()
                        || value.as_str().is_some_and(|source| {
                            source.len() <= 27_962_000
                                && (matches!(
                                    source,
                                    "builtin:Cyber Grid"
                                        | "builtin:Sunset Wave"
                                        | "builtin:Forest Mist"
                                ) || source.starts_with("data:image/"))
                        })
                }
                "fill_media_name" => value.is_null() || value.is_string(),
                "fill_media_fit" => value
                    .as_str()
                    .is_some_and(|fit| matches!(fit, "cover" | "contain" | "stretch")),
                "stroke_cap" => value
                    .as_str()
                    .is_some_and(|cap| matches!(cap, "butt" | "round" | "square")),
                "stroke_join" => value
                    .as_str()
                    .is_some_and(|join| matches!(join, "bevel" | "round" | "miter")),
                "border_position" => value
                    .as_str()
                    .is_some_and(|position| matches!(position, "inside" | "center" | "outside")),
                "border_shadow_easing" => value.as_str().is_some_and(|easing| {
                    matches!(easing, "linear" | "ease-in" | "ease-out" | "ease-in-out")
                }),
                "opacity_easing" => value.as_str().is_some_and(|easing| {
                    matches!(easing, "linear" | "ease-in" | "ease-out" | "ease-in-out")
                }),
                "blend_mode" => value.as_str().is_some_and(|mode| {
                    matches!(
                        mode,
                        "normal"
                            | "multiply"
                            | "darken"
                            | "darker-color"
                            | "color-burn"
                            | "linear-burn"
                            | "screen"
                            | "lighten"
                            | "lighter-color"
                            | "color-dodge"
                            | "linear-dodge"
                            | "overlay"
                            | "soft-light"
                            | "hard-light"
                            | "soft-overlay"
                            | "vivid-light"
                            | "linear-light"
                            | "pin-light"
                            | "difference"
                            | "exclusion"
                            | "subtract"
                            | "divide"
                            | "hue"
                            | "saturation"
                            | "color"
                            | "luminance"
                            | "mask"
                            | "exclude"
                    )
                }),
                _ => return Err(format!("property cannot be updated: {key}")),
            };
            if !valid {
                return Err(format!("invalid value for property: {key}"));
            }
            layer
                .as_object_mut()
                .ok_or("layer metadata entry is not an object")?
                .insert(key.clone(), value.clone());
        }
        let start = layer["start_sec"].as_f64().unwrap_or(0.0);
        let end = layer["end_sec"].as_f64().unwrap_or(0.0);
        if end <= start {
            return Err("end_sec must be greater than start_sec".into());
        }
        layer.clone()
    };
    sync_media_layer(&mut project, id, &result);
    store_project(&project)?;
    Ok(result)
}

fn sync_media_layer(project: &mut Project, id: &str, layer: &Value) {
    if layer.get("kind").and_then(Value::as_str) != Some("media") {
        return;
    }
    let fps =
        project.frame_rate.numerator.max(1) as f64 / project.frame_rate.denominator.max(1) as f64;
    let Some(track) = project.tracks.iter_mut().find(|track| track.id == id) else {
        return;
    };
    if let Some(visible) = layer.get("visible").and_then(Value::as_bool) {
        track.hidden = !visible;
    }
    if layer.get("muted_audio").is_some() || layer.get("volume").is_some() {
        track.muted = layer
            .get("muted_audio")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || layer
                .get("volume")
                .and_then(Value::as_f64)
                .is_some_and(|volume| volume <= 0.0);
    }
    let Some(clip) = track.clips.first_mut() else {
        return;
    };
    if let (Some(start), Some(end)) = (
        layer.get("start_sec").and_then(Value::as_f64),
        layer.get("end_sec").and_then(Value::as_f64),
    ) {
        clip.start_frame = (start * fps).round() as u64;
        clip.duration_frames = ((end - start).max(0.0) * fps).round().max(1.0) as u64;
    }
    if let Some(speed) = layer.get("speed").and_then(Value::as_f64) {
        clip.playback_speed = exoalign_shared::project::Rational {
            numerator: (speed.clamp(0.25, 4.0) * 100.0).round() as u32,
            denominator: 100,
        };
    }
}

fn timeline_set_playhead(args: &Value) -> Result<Value, String> {
    let frame = args
        .get("frame")
        .and_then(Value::as_u64)
        .ok_or("frame must be a non-negative integer")?;
    let mut project = active_project()?;
    if frame > project.duration_frames {
        return Err("frame exceeds the project duration".into());
    }
    project
        .metadata
        .insert(PLAYHEAD_KEY.to_owned(), Value::from(frame));
    store_project(&project)?;
    Ok(json!({"frame":frame,"duration_frames":project.duration_frames}))
}

fn layer_delete(args: &Value) -> Result<Value, String> {
    let id = args
        .get("layer_id")
        .and_then(Value::as_str)
        .ok_or("layer_id is required")?;
    let mut project = active_project()?;
    let layers = layers_mut(&mut project)?;
    let index = layer_index(layers, id)?;
    let removed = layers.remove(index);
    store_project(&project)?;
    Ok(json!({"deleted":removed,"project_id":project.id}))
}

fn layer_duplicate(args: &Value) -> Result<Value, String> {
    let id = args
        .get("layer_id")
        .and_then(Value::as_str)
        .ok_or("layer_id is required")?;
    let mut project = active_project()?;
    let layers = layers_mut(&mut project)?;
    let index = layer_index(layers, id)?;
    let mut duplicate = layers[index].clone();
    duplicate["id"] = json!(new_id("layer"));
    let original_name = duplicate["name"].as_str().unwrap_or("Layer").to_owned();
    duplicate["name"] = json!(format!("{original_name} copy"));
    layers.insert(index + 1, duplicate.clone());
    store_project(&project)?;
    Ok(duplicate)
}

fn layer_split(args: &Value) -> Result<Value, String> {
    let id = args
        .get("layer_id")
        .and_then(Value::as_str)
        .ok_or("layer_id is required")?;
    let mut project = active_project()?;
    let fps = project.frame_rate.numerator as f64 / project.frame_rate.denominator as f64;
    let frame = args
        .get("frame")
        .and_then(Value::as_u64)
        .or_else(|| project.metadata.get(PLAYHEAD_KEY).and_then(Value::as_u64))
        .unwrap_or(0);
    let split = frame as f64 / fps;
    let layers = layers_mut(&mut project)?;
    let index = layer_index(layers, id)?;
    let original = &mut layers[index];
    let start = original["start_sec"]
        .as_f64()
        .ok_or("layer start_sec is invalid")?;
    let end = original["end_sec"]
        .as_f64()
        .ok_or("layer end_sec is invalid")?;
    if split <= start || split >= end {
        return Err("split point must be inside the layer duration".into());
    }
    let mut right = original.clone();
    right["id"] = json!(new_id("layer"));
    right["name"] = json!(format!(
        "{} 2",
        original["name"].as_str().unwrap_or("Layer")
    ));
    right["start_sec"] = json!(split);
    original["end_sec"] = json!(split);
    layers.insert(index + 1, right.clone());
    let result = json!({"left":layers[index],"right":right});
    store_project(&project)?;
    Ok(result)
}

fn layer_effect(args: &Value, add: bool) -> Result<Value, String> {
    let id = args
        .get("layer_id")
        .and_then(Value::as_str)
        .ok_or("layer_id is required")?;
    let mut project = active_project()?;
    let layers = layers_mut(&mut project)?;
    let index = layer_index(layers, id)?;
    let effects = layers[index]
        .get_mut("effects")
        .and_then(Value::as_array_mut)
        .ok_or("layer effects are not an array")?;
    if add {
        let effect_type = args
            .get("effect_type")
            .and_then(Value::as_str)
            .ok_or("effect_type is required")?;
        if effect_type.trim().is_empty() {
            return Err("effect_type cannot be empty".into());
        }
        let parameters = args
            .get("parameters")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let effect = json!({
            "id":new_id("effect"), "effect_type":effect_type, "enabled":true,
            "parameters":parameters, "keyframes":BTreeMap::<String, Vec<Value>>::new()
        });
        effects.push(effect.clone());
        store_project(&project)?;
        Ok(effect)
    } else {
        let effect_id = args
            .get("effect_id")
            .and_then(Value::as_str)
            .ok_or("effect_id is required")?;
        let position = effects
            .iter()
            .position(|effect| effect.get("id").and_then(Value::as_str) == Some(effect_id))
            .ok_or_else(|| format!("effect not found: {effect_id}"))?;
        let removed = effects.remove(position);
        store_project(&project)?;
        Ok(removed)
    }
}

fn call_tool(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "assets_list" => list_assets(args),
        "effect_inspect" => inspect_effect(args),
        "project_get" => active_project()
            .and_then(|project| serde_json::to_value(project).map_err(|error| error.to_string())),
        "project_set_title" => {
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .ok_or("title is required")?;
            if title.trim().is_empty() {
                return Err("title cannot be empty".into());
            }
            let mut project = active_project()?;
            project.title = title.trim().to_owned();
            store_project(&project)?;
            serde_json::to_value(project).map_err(|error| error.to_string())
        }
        "layer_add" => layer_create(args),
        "layer_update" => layer_update(args),
        "layer_delete" => layer_delete(args),
        "layer_duplicate" => layer_duplicate(args),
        "layer_split" => layer_split(args),
        "timeline_set_playhead" => timeline_set_playhead(args),
        "layer_effect_add" => layer_effect(args, true),
        "layer_effect_remove" => layer_effect(args, false),
        _ => Err(format!("unknown tool: {name}")),
    }
}

fn rpc(request: Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "initialize" => Some(
            json!({"protocolVersion":"2025-03-26","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"exoalign-local","version":env!("CARGO_PKG_VERSION")}}),
        ),
        "notifications/initialized" | "notifications/cancelled" => None,
        "ping" => Some(json!({})),
        "tools/list" => Some(json!({"tools":tool_catalog()})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let response = call_tool(name, &args);
            Some(match response {
                Ok(value) => {
                    json!({"content":[{"type":"text","text":value.to_string()}],"structuredContent":value,"isError":false})
                }
                Err(error) => json!({"content":[{"type":"text","text":error}],"isError":true}),
            })
        }
        _ => {
            Some(json!({"__error":{"code":-32601,"message":format!("method not found: {method}")}}))
        }
    }?;
    let id = id?;
    if let Some(error) = result.get("__error") {
        return Some(json!({"jsonrpc":"2.0","id":id,"error":error}));
    }
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn respond(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn valid_host(headers: &str, port: u16) -> bool {
    headers
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("host").then_some(value.trim())
        })
        .is_some_and(|host| {
            host.eq_ignore_ascii_case(&format!("localhost:{port}"))
                || host.eq_ignore_ascii_case(&format!("127.0.0.1:{port}"))
        })
}

fn valid_origin(headers: &str, port: u16) -> bool {
    headers
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("origin").then_some(value.trim())
        })
        .is_none_or(|origin| {
            origin.eq_ignore_ascii_case(&format!("http://localhost:{port}"))
                || origin.eq_ignore_ascii_case(&format!("http://127.0.0.1:{port}"))
        })
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json") => "application/json",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn static_file(route: &str) -> Result<(Vec<u8>, &'static str), String> {
    if route == "/" {
        return Ok((WEB_INDEX.as_bytes().to_vec(), "text/html; charset=utf-8"));
    }
    let relative = route.trim_start_matches('/');
    let relative_path = Path::new(relative);
    if relative_path
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("invalid static path".into());
    }
    let root = web_root()
        .canonicalize()
        .map_err(|error| format!("web editor assets are unavailable: {error}"))?;
    let path = root.join(relative_path);
    let canonical = path
        .canonicalize()
        .map_err(|_| "static asset not found".to_owned())?;
    if !canonical.starts_with(&root) || !canonical.is_file() {
        return Err("static asset not found".into());
    }
    let mime = content_type(&canonical);
    fs::read(canonical)
        .map(|bytes| (bytes, mime))
        .map_err(|error| format!("cannot read static asset: {error}"))
}

fn handle(mut stream: TcpStream, port: u16) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    let mut request = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = match stream.read(&mut chunk) {
            Ok(n) => n,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return respond(
                    &mut stream,
                    "408 Request Timeout",
                    "text/plain; charset=utf-8",
                    b"request timed out",
                );
            }
            Err(error) => return Err(error),
        };
        if n == 0 {
            break;
        }
        request.extend_from_slice(&chunk[..n]);
        if request.len() > MAX_BODY + 16 * 1024 {
            break;
        }
        if let Some(header_end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&request[..header_end]);
            let length = headers
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            if length > MAX_BODY {
                break;
            }
            if request.len() >= header_end + 4 + length {
                break;
            }
        }
    }
    let Some(header_end) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
        return respond(
            &mut stream,
            "400 Bad Request",
            "text/plain; charset=utf-8",
            b"invalid HTTP request",
        );
    };
    let headers = String::from_utf8_lossy(&request[..header_end]);
    if !valid_host(&headers, port) {
        return respond(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"Host must be localhost",
        );
    }
    let mut request_parts = headers.lines().next().unwrap_or("").split_whitespace();
    let method = request_parts.next().unwrap_or("");
    let route = request_parts
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");
    if (route.starts_with("/api/") || route.starts_with("/mcp")) && !valid_origin(&headers, port) {
        return respond(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"cross-origin requests are not allowed",
        );
    }
    let body_start = header_end + 4;
    let length = headers
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .and_then(|value| value.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    if length > MAX_BODY || request.len() < body_start + length {
        return respond(
            &mut stream,
            "413 Payload Too Large",
            "text/plain; charset=utf-8",
            b"invalid or oversized request",
        );
    }
    let body = &request[body_start..body_start + length];
    match (method, route) {
        ("GET", "/api/projects") => match list_projects() {
            Ok(projects) => respond(
                &mut stream,
                "200 OK",
                "application/json",
                projects.to_string().as_bytes(),
            ),
            Err(error) => respond(
                &mut stream,
                "500 Internal Server Error",
                "text/plain; charset=utf-8",
                error.as_bytes(),
            ),
        },
        ("POST", "/api/projects") => {
            let args = match serde_json::from_slice::<Value>(body) {
                Ok(args) => args,
                Err(error) => {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "text/plain; charset=utf-8",
                        error.to_string().as_bytes(),
                    )
                }
            };
            match create_project(&args) {
                Ok(project) => match serde_json::to_vec(&project) {
                    Ok(body) => respond(&mut stream, "201 Created", "application/json", &body),
                    Err(error) => respond(
                        &mut stream,
                        "500 Internal Server Error",
                        "text/plain; charset=utf-8",
                        error.to_string().as_bytes(),
                    ),
                },
                Err(error) => respond(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain; charset=utf-8",
                    error.as_bytes(),
                ),
            }
        }
        ("POST", "/api/projects/open") => {
            let request = match serde_json::from_slice::<Value>(body) {
                Ok(request) => request,
                Err(error) => {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "text/plain; charset=utf-8",
                        error.to_string().as_bytes(),
                    )
                }
            };
            let Some(id) = request.get("id").and_then(Value::as_str) else {
                return respond(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain; charset=utf-8",
                    b"project id is required",
                );
            };
            match open_project_from_library(id) {
                Ok(project) => match serde_json::to_vec(&project) {
                    Ok(body) => respond(&mut stream, "200 OK", "application/json", &body),
                    Err(error) => respond(
                        &mut stream,
                        "500 Internal Server Error",
                        "text/plain; charset=utf-8",
                        error.to_string().as_bytes(),
                    ),
                },
                Err(error) => respond(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain; charset=utf-8",
                    error.as_bytes(),
                ),
            }
        }
        ("POST", "/api/projects/import") => {
            let project = match serde_json::from_slice::<Project>(body) {
                Ok(project) => project,
                Err(error) => {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "text/plain; charset=utf-8",
                        error.to_string().as_bytes(),
                    )
                }
            };
            match import_project(project) {
                Ok(project) => match serde_json::to_vec(&project) {
                    Ok(body) => respond(&mut stream, "201 Created", "application/json", &body),
                    Err(error) => respond(
                        &mut stream,
                        "500 Internal Server Error",
                        "text/plain; charset=utf-8",
                        error.to_string().as_bytes(),
                    ),
                },
                Err(error) => respond(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain; charset=utf-8",
                    error.as_bytes(),
                ),
            }
        }
        ("GET", "/api/project") => match active_project() {
            Ok(project) => match serde_json::to_vec(&project) {
                Ok(body) => respond(&mut stream, "200 OK", "application/json", &body),
                Err(error) => respond(
                    &mut stream,
                    "500 Internal Server Error",
                    "text/plain; charset=utf-8",
                    error.to_string().as_bytes(),
                ),
            },
            Err(error) => respond(
                &mut stream,
                "500 Internal Server Error",
                "text/plain; charset=utf-8",
                error.as_bytes(),
            ),
        },
        ("PUT", "/api/project") => match serde_json::from_slice::<Project>(body) {
            Ok(project) => match store_project(&project) {
                Ok(()) => respond(
                    &mut stream,
                    "200 OK",
                    "application/json",
                    br#"{"saved":true}"#,
                ),
                Err(error) => respond(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain; charset=utf-8",
                    error.as_bytes(),
                ),
            },
            Err(error) => respond(
                &mut stream,
                "400 Bad Request",
                "text/plain; charset=utf-8",
                error.to_string().as_bytes(),
            ),
        },
        ("POST", "/api/tool") => {
            let request = match serde_json::from_slice::<Value>(body) {
                Ok(request) => request,
                Err(error) => {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "application/json",
                        json!({"error":format!("invalid request JSON: {error}")})
                            .to_string()
                            .as_bytes(),
                    )
                }
            };
            let name = request.get("name").and_then(Value::as_str).unwrap_or("");
            let args = request.get("arguments").unwrap_or(&Value::Null);
            match call_tool(name, args) {
                Ok(result) => respond(
                    &mut stream,
                    "200 OK",
                    "application/json",
                    result.to_string().as_bytes(),
                ),
                Err(error) => respond(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    json!({"error":error}).to_string().as_bytes(),
                ),
            }
        }
        ("GET", "/mcp") | ("GET", "/mcp/") => respond(
            &mut stream,
            "200 OK",
            "application/json",
            br#"{"name":"ExoAlight local MCP","endpoint":"POST /mcp/","transport":"JSON-RPC 2.0","tools":"/mcp/tools"}"#,
        ),
        ("GET", "/mcp/tools") => respond(
            &mut stream,
            "200 OK",
            "application/json",
            &tool_catalog().to_string().into_bytes(),
        ),
        ("POST", "/mcp") | ("POST", "/mcp/") => {
            let parsed = serde_json::from_slice::<Value>(body);
            let response = match parsed {
                Ok(request) => rpc(request),
                Err(error) => Some(json!({
                    "jsonrpc":"2.0", "id":null,
                    "error":{"code":-32700,"message":format!("invalid JSON: {error}")}
                })),
            };
            if let Some(response) = response {
                respond(
                    &mut stream,
                    "200 OK",
                    "application/json",
                    response.to_string().as_bytes(),
                )
            } else {
                respond(&mut stream, "202 Accepted", "application/json", b"")
            }
        }
        ("GET", _) => match static_file(route) {
            Ok((bytes, mime)) => respond(&mut stream, "200 OK", mime, &bytes),
            Err(error) => respond(
                &mut stream,
                "404 Not Found",
                "text/plain; charset=utf-8",
                error.as_bytes(),
            ),
        },
        _ => respond(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            b"method not allowed",
        ),
    }
}

pub fn configured_port() -> std::io::Result<u16> {
    let port = match env::var("EXOALIGN_MCP_PORT") {
        Ok(value) => value.parse::<u16>().map_err(|error| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("invalid EXOALIGN_MCP_PORT {value:?}: {error}"),
            )
        })?,
        Err(env::VarError::NotPresent) => DEFAULT_PORT,
        Err(error) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("cannot read EXOALIGN_MCP_PORT: {error}"),
            ));
        }
    };
    if port == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "EXOALIGN_MCP_PORT must be between 1 and 65535",
        ));
    }
    Ok(port)
}

fn bind_local_listener(port: u16) -> std::io::Result<TcpListener> {
    let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let listener = TcpListener::bind(address)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn serve(listener: TcpListener, port: u16, shutdown: Option<&AtomicBool>) -> std::io::Result<()> {
    let address = listener.local_addr()?;
    eprintln!("ExoAlight Web + MCP listening on http://{address}/");
    while !shutdown.is_some_and(|flag| flag.load(Ordering::Acquire)) {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Err(error) = handle(stream, port) {
                    eprintln!("request failed: {error}");
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub struct EmbeddedServer {
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<std::io::Result<()>>>,
}

impl EmbeddedServer {
    fn start(port: u16) -> std::io::Result<Self> {
        let listener = bind_local_listener(port)?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let server_shutdown = Arc::clone(&shutdown);
        let thread = thread::Builder::new()
            .name("exoalight-web-server".to_owned())
            .spawn(move || serve(listener, port, Some(&server_shutdown)))?;
        Ok(Self {
            shutdown,
            thread: Some(thread),
        })
    }
}

impl Drop for EmbeddedServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            match thread.join() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => eprintln!("Web/MCP server stopped with an error: {error}"),
                Err(_) => eprintln!("Web/MCP server thread panicked during shutdown"),
            }
        }
    }
}

fn is_exoalight_server(port: u16) -> bool {
    let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let Ok(mut stream) =
        TcpStream::connect_timeout(&address, std::time::Duration::from_millis(300))
    else {
        return false;
    };
    if stream
        .set_read_timeout(Some(std::time::Duration::from_millis(500)))
        .is_err()
        || stream
            .write_all(
                format!(
                    "GET /mcp/ HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .is_err()
    {
        return false;
    }
    let mut response = Vec::new();
    stream.take(4096).read_to_end(&mut response).is_ok_and(|_| {
        let response = String::from_utf8_lossy(&response);
        response.starts_with("HTTP/1.1 200 OK")
            && response.contains(r#""name":"ExoAlight local MCP""#)
    })
}

pub fn start_for_native() -> std::io::Result<(u16, Option<EmbeddedServer>)> {
    start_for_native_at(configured_port()?)
}

fn start_for_native_at(port: u16) -> std::io::Result<(u16, Option<EmbeddedServer>)> {
    match EmbeddedServer::start(port) {
        Ok(server) => Ok((port, Some(server))),
        Err(error)
            if error.kind() == std::io::ErrorKind::AddrInUse && is_exoalight_server(port) =>
        {
            eprintln!("Reusing the existing ExoAlight server on 127.0.0.1:{port}.");
            Ok((port, None))
        }
        Err(error) => Err(error),
    }
}

pub fn run() -> std::io::Result<()> {
    let port = configured_port()?;
    serve(bind_local_listener(port)?, port, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use exoalign_shared::project::{Clip, Rational, Track, TrackKind};
    use std::net::TcpListener;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    struct ProjectEnvironment {
        project_path: Option<std::ffi::OsString>,
        projects_dir: Option<std::ffi::OsString>,
    }

    impl ProjectEnvironment {
        fn set(project_path: &Path, projects_dir: Option<&Path>) -> Self {
            let previous = Self {
                project_path: env::var_os("EXOALIGHT_PROJECT_PATH"),
                projects_dir: env::var_os("EXOALIGHT_PROJECTS_DIR"),
            };
            env::set_var("EXOALIGHT_PROJECT_PATH", project_path);
            if let Some(projects_dir) = projects_dir {
                env::set_var("EXOALIGHT_PROJECTS_DIR", projects_dir);
            }
            previous
        }
    }

    impl Drop for ProjectEnvironment {
        fn drop(&mut self) {
            if let Some(value) = self.project_path.take() {
                env::set_var("EXOALIGHT_PROJECT_PATH", value);
            } else {
                env::remove_var("EXOALIGHT_PROJECT_PATH");
            }
            if let Some(value) = self.projects_dir.take() {
                env::set_var("EXOALIGHT_PROJECTS_DIR", value);
            } else {
                env::remove_var("EXOALIGHT_PROJECTS_DIR");
            }
        }
    }

    fn response_json(response: &str) -> Value {
        let body = response.split("\r\n\r\n").nth(1).unwrap();
        serde_json::from_str(body).unwrap()
    }

    fn http_request(method: &str, path: &str, body: &str) -> String {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle(stream, port).unwrap();
        });
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        server.join().unwrap();
        response
    }

    fn get_from_running_server(port: u16, path: &str) -> String {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    fn available_port() -> u16 {
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    #[test]
    fn native_server_serves_the_same_editor_and_stops_with_its_owner() {
        let port = available_port();
        let (_, server) = start_for_native_at(port).unwrap();
        let server = server.expect("native mode should start its own server");
        let response = get_from_running_server(port, "/");
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("<title>ExoAlight Motion Editor</title>"));
        drop(server);
        assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
    }

    #[test]
    fn native_server_reuses_an_existing_exoalight_server() {
        let port = available_port();
        let (_, server) = start_for_native_at(port).unwrap();
        let server = server.expect("first native launch owns the server");
        let (reused_port, reused_server) = start_for_native_at(port).unwrap();
        assert_eq!(reused_port, port);
        assert!(reused_server.is_none());
        assert!(
            get_from_running_server(port, "/").contains("<title>ExoAlight Motion Editor</title>")
        );
        drop(server);
    }

    #[test]
    fn initialize_and_tools_list_return_mcp_shapes() {
        let initialized =
            rpc(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}})).unwrap();
        assert_eq!(
            initialized["result"]["serverInfo"]["name"],
            "exoalign-local"
        );
        let listed = rpc(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        assert!(listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "layer_add"));
        assert!(listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "timeline_set_playhead"));
    }

    #[test]
    fn mcp_mutations_are_visible_in_the_persistent_project() {
        let _environment_lock = ENV_LOCK.lock().unwrap();
        let path = env::temp_dir().join(format!(
            "exoalight-mcp-test-{}-{}.json",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let _environment = ProjectEnvironment::set(&path, None);

        let created = call_tool("layer_add", &json!({"kind":"shape","shape":"circle"})).unwrap();
        let id = created["layer"]["id"].as_str().unwrap();
        call_tool(
            "layer_update",
            &json!({"layer_id":id,"properties":{
                "name":"MCP Circle",
                "position":[0.25,0.75],
                "opacity_keyframes":[{"time_sec":1.0,"opacity":0.65}],
                "opacity_easing":"ease-in-out",
                "fill_mode":"gradient",
                "gradient_type":"radial",
                "gradient_angle":215.0,
                "gradient_stops":[
                    {"position":12.0,"color":[20,30,40,255]},
                    {"position":92.0,"color":[210,220,230,255]}
                ],
                "blend_mode":"screen",
                "stroke_enabled":true,
                "stroke_width":3.0,
                "stroke_cap":"square",
                "stroke_join":"round",
                "stroke_start":8.0,
                "stroke_end":94.0,
                "border_added":true,
                "border_enabled":true,
                "border_color":[255,40,100,255],
                "border_width":6.0,
                "border_position":"outside",
                "border_shadow_keyframes":[{"time_sec":1.0,"tab":"border"}],
                "border_shadow_easing":"ease-in-out",
                "shadow_alpha":0.5,
                "speed":2.0,
                "volume":120.0,
                "muted_audio":true
            }}),
        )
        .unwrap();
        call_tool(
            "layer_update",
            &json!({"layer_id":id,"properties":{
                "fill_mode":"media",
                "fill_media_source":"builtin:Cyber Grid",
                "fill_media_name":"Cyber Grid",
                "fill_media_fit":"contain",
                "blend_mode":"soft-light"
            }}),
        )
        .unwrap();
        assert!(call_tool(
            "layer_update",
            &json!({"layer_id":id,"properties":{"speed":4.1}})
        )
        .is_err());
        assert!(call_tool(
            "layer_update",
            &json!({"layer_id":id,"properties":{"fill_media_source":"/etc/passwd"}})
        )
        .is_err());
        assert!(call_tool(
            "layer_update",
            &json!({"layer_id":id,"properties":{
                "opacity_keyframes":[{"time_sec":1.0,"opacity":1.2}]
            }})
        )
        .is_err());
        call_tool("timeline_set_playhead", &json!({"frame":60})).unwrap();
        let duplicate = call_tool("layer_duplicate", &json!({"layer_id":id})).unwrap();
        assert_ne!(duplicate["id"], id);
        call_tool(
            "layer_effect_add",
            &json!({"layer_id":id,"effect_type":"brightnesscontrast","parameters":{"brightness":0.2}}),
        )
        .unwrap();
        call_tool("layer_split", &json!({"layer_id":id,"frame":30})).unwrap();

        let project = call_tool("project_get", &json!({})).unwrap();
        let layers = project["metadata"][LAYERS_KEY].as_array().unwrap();
        assert_eq!(layers.len(), 3);
        assert_eq!(layers[0]["name"], "MCP Circle");
        assert_eq!(layers[0]["opacity_keyframes"][0]["opacity"], 0.65);
        assert_eq!(layers[0]["opacity_easing"], "ease-in-out");
        assert_eq!(layers[0]["fill_mode"], "media");
        assert_eq!(layers[0]["fill_media_source"], "builtin:Cyber Grid");
        assert_eq!(layers[0]["fill_media_fit"], "contain");
        assert_eq!(layers[0]["gradient_type"], "radial");
        assert_eq!(layers[0]["gradient_angle"], 215.0);
        assert_eq!(layers[0]["gradient_stops"][0]["position"], 12.0);
        assert_eq!(layers[0]["stroke_cap"], "square");
        assert_eq!(layers[0]["stroke_join"], "round");
        assert_eq!(layers[0]["stroke_start"], 8.0);
        assert_eq!(layers[0]["stroke_end"], 94.0);
        assert_eq!(layers[0]["border_added"], true);
        assert_eq!(layers[0]["border_position"], "outside");
        assert_eq!(layers[0]["border_shadow_keyframes"][0]["tab"], "border");
        assert_eq!(layers[0]["border_shadow_easing"], "ease-in-out");
        assert_eq!(layers[0]["blend_mode"], "soft-light");
        assert_eq!(layers[0]["speed"], 2.0);
        assert_eq!(layers[0]["effects"].as_array().unwrap().len(), 1);
        assert_eq!(project["metadata"][PLAYHEAD_KEY], 60);
        assert_eq!(
            load_project(&path).unwrap().metadata[LAYERS_KEY]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        call_tool("layer_delete", &json!({"layer_id":duplicate["id"]})).unwrap();

        let web_add = http_request(
            "POST",
            "/api/tool",
            r#"{"name":"layer_add","arguments":{"kind":"text","text":"Shared"}} "#,
        );
        assert!(web_add.starts_with("HTTP/1.1 200 OK"));
        let response_body = web_add.split("\r\n\r\n").nth(1).unwrap();
        let created: Value = serde_json::from_str(response_body).unwrap();
        assert_eq!(created["layer"]["text"], "Shared");

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn projects_can_be_created_opened_imported_and_shared() {
        let _environment_lock = ENV_LOCK.lock().unwrap();
        let root = env::temp_dir().join(format!(
            "exoalight-projects-test-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let active_path = root.join("active.json");
        let projects_path = root.join("projects");
        let _environment = ProjectEnvironment::set(&active_path, Some(&projects_path));

        let initial_list = response_json(&http_request("GET", "/api/projects", ""));
        let active_id = initial_list["active_project_id"].as_str().unwrap();
        assert!(initial_list["projects"][0]["shared_session"]
            .as_bool()
            .unwrap());

        let created_response = http_request(
            "POST",
            "/api/projects",
            r#"{"title":"Second Project","width":1280,"height":720,"fps":24}"#,
        );
        assert!(created_response.starts_with("HTTP/1.1 201 Created"));
        let created: Project = serde_json::from_value(response_json(&created_response)).unwrap();
        assert_eq!(created.title, "Second Project");
        assert_eq!(load_project(&active_path).unwrap().id, created.id);

        call_tool("project_set_title", &json!({"title":"Edited Second"})).unwrap();
        let project_path = project_file_path(&created.id).unwrap();
        assert_eq!(load_project(&project_path).unwrap().title, "Edited Second");

        let list = response_json(&http_request("GET", "/api/projects", ""));
        let preserved = list["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|project| project["title"] == "Untitled Project")
            .unwrap();
        let preserved_id = preserved["id"].as_str().unwrap().to_owned();
        assert_ne!(preserved_id, active_id);
        let opened_response = http_request(
            "POST",
            "/api/projects/open",
            &json!({"id":preserved_id}).to_string(),
        );
        assert!(opened_response.starts_with("HTTP/1.1 200 OK"));
        assert_eq!(load_project(&active_path).unwrap().id, preserved_id);

        let imported = Project::new(
            "from-external-file",
            "Imported Project",
            640,
            480,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        let imported_response = http_request(
            "POST",
            "/api/projects/import",
            &serde_json::to_string(&imported).unwrap(),
        );
        assert!(imported_response.starts_with("HTTP/1.1 201 Created"));
        let imported_result: Project =
            serde_json::from_value(response_json(&imported_response)).unwrap();
        assert_ne!(imported_result.id, imported.id);
        assert_eq!(load_project(&active_path).unwrap().id, imported_result.id);
        assert!(
            http_request("POST", "/api/projects/open", r#"{"id":"../active"}"#)
                .starts_with("HTTP/1.1 400 Bad Request")
        );

        drop(_environment);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mcp_media_updates_keep_project_tracks_in_sync() {
        let mut project = Project::new(
            "media-sync-test",
            "Media sync",
            1920,
            1080,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        project.tracks.push(Track {
            id: "media-layer".to_owned(),
            name: "Footage".to_owned(),
            kind: TrackKind::Video,
            muted: false,
            hidden: false,
            clips: vec![Clip {
                id: "clip".to_owned(),
                media_id: "media".to_owned(),
                start_frame: 0,
                duration_frames: 30,
                source_in_ms: 0,
                source_out_ms: None,
                playback_speed: Rational::ONE,
                reverse: false,
                effects: Vec::new(),
                keyframes: BTreeMap::new(),
            }],
        });
        let layer = json!({
            "kind":"media",
            "visible":false,
            "muted_audio":true,
            "speed":2.5,
            "start_sec":2.0,
            "end_sec":5.0
        });
        sync_media_layer(&mut project, "media-layer", &layer);
        let track = &project.tracks[0];
        assert!(track.hidden);
        assert!(track.muted);
        assert_eq!(track.clips[0].start_frame, 60);
        assert_eq!(track.clips[0].duration_frames, 90);
        assert_eq!(
            track.clips[0].playback_speed,
            Rational {
                numerator: 250,
                denominator: 100,
            }
        );

        sync_media_layer(
            &mut project,
            "media-layer",
            &json!({"kind":"media","start_sec":1.0,"end_sec":3.0}),
        );
        assert!(project.tracks[0].muted);
        assert_eq!(project.tracks[0].clips[0].playback_speed.numerator, 250);
    }

    #[test]
    fn mcp_trailing_slash_is_served_over_http() {
        let response = http_request(
            "POST",
            "/mcp/",
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/list"}"#,
        );
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains(r#""name":"layer_add""#));
    }

    #[test]
    fn browser_editor_is_served_without_wasm_and_uses_project_actions() {
        let response = http_request("GET", "/", "");
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("<canvas id=\"canvas\"></canvas>"));
        assert!(response.contains("./pkg/exoalign_app.js"));
        assert!(!response.contains("Use the native app to switch projects"));
    }

    #[test]
    fn asset_paths_reject_parent_and_absolute_segments() {
        assert!(safe_asset_path("effects/glow.json").is_some());
        assert!(safe_asset_path("effects/../../etc/passwd").is_none());
        assert!(safe_asset_path("/etc/passwd").is_none());
    }

    #[test]
    fn effect_inspection_validates_bundled_schema() {
        let effect = inspect_effect(&json!({"path":"effects/brightnesscontrast.json"})).unwrap();
        assert_eq!(effect["id"], "brightnesscontrast");
    }
}
