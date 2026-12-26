use exoalight_shared::effects::EffectDefinition;
use exoalight_shared::project::{FrameRate, Project};
mod storage;
use serde_json::{json, Value};
use storage::{load_project, save_project};
mod catalog;
pub(crate) mod exports;
mod library;
#[cfg(any(target_os = "android", test))]
pub(crate) use library::placeholder;
mod live;
pub(crate) mod tunnel;

#[cfg(target_os = "android")]
pub(crate) use live::repaint_window;
pub(crate) use live::{generation as live_generation, watch_window};
mod transfer;
mod view;
mod workspace;
#[cfg(test)]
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
pub(crate) use view::poll as poll_view;

const DEFAULT_PORT: u16 = 20343;
const MAX_BODY: usize = 64 * 1024 * 1024;
const LAYERS_KEY: &str = "exoalign.editor.layers";
const PLAYHEAD_KEY: &str = "exoalign.editor.playhead_frame";
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn project_path() -> PathBuf {
    env::var_os("EXOALIGHT_PROJECT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join("exoalight-active-project.json"))
}

pub(crate) fn projects_dir() -> PathBuf {
    storage::projects_dir()
}

fn project_file_path(id: &str) -> Result<PathBuf, String> {
    storage::document(&projects_dir(), id)
}

fn new_id(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}-{}",
        std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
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
        new_id("empty"),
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

// A damaged active bridge must not hide unrelated XML files. Only a
// user-initiated switch may replace it. Keep the bytes first for recovery.
fn preserve_unreadable_session() -> Result<(), String> {
    use exoalight_shared::storage::{load_project as load_json, StorageError};
    let path = project_path();
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("The shared session must be a regular file".into());
    }
    if path.extension().is_some_and(|ext| ext == "xml") {
        return Err("Back up the damaged custom XML session before switching projects.".into());
    }
    match load_json(&path) {
        Ok(_) => Ok(()),
        Err(StorageError::Io(error)) => Err(error.to_string()),
        Err(error) => {
            let dir = projects_dir().join("Recovery");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                return Err("Cannot open local recovery folder".into());
            }
            let copy = dir.join(format!("{}.json", new_id("session")));
            let mut file = fs::File::create_new(&copy).map_err(|e| e.to_string())?;
            let mut original = fs::File::open(&path).map_err(|e| e.to_string())?;
            std::io::copy(&mut original, &mut file)
                .and_then(|_| file.sync_all())
                .map_err(|e| e.to_string())?;
            eprintln!("Unreadable session saved at {}. {error}", copy.display());
            Ok(())
        }
    }
}

fn preserve_session(draft: bool) -> Result<(), String> {
    match library::preserve_previous(draft) {
        Ok(()) => Ok(()),
        Err(_) if active_project().is_err() => preserve_unreadable_session(),
        Err(e) => Err(e),
    }
}

// Serialize read/modify/write operations across MCP clients and
// native editors that share the same library. The OS drops the lock on exit.
// Do not hold it across network I/O or an idle /api/view request.
fn session_lock() -> Result<fs::File, String> {
    let dir = projects_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(storage::lock_path(&dir))
        .map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    storage::copy_previous_library()?;
    Ok(lock)
}

pub(crate) fn snapshot(
    load: impl FnOnce() -> Result<Project, String>,
) -> Result<(Project, String), String> {
    let _guard = session_lock()?;
    Ok((load()?, live::document()))
}

pub(crate) fn manage_projects(args: &Value) -> Result<Value, String> {
    let _guard = session_lock()?;
    library::manage(args)
}

// A stale edit stays in the client until the user chooses to open a copy
// or reload the newer shared version. Unversioned API clients remain valid.
pub(crate) fn save_session(project: &Project, base: &str) -> Result<Option<String>, String> {
    let _guard = session_lock()?;
    if !base.is_empty() && base != live::document() {
        return Ok(None);
    }
    store_project(project)?;
    Ok(Some(live::document()))
}

pub(crate) fn store_project(project: &Project) -> Result<(), String> {
    store_change(project, None)
}

fn store_change(project: &Project, layer: Option<&Value>) -> Result<(), String> {
    project
        .validate()
        .map_err(|error| format!("invalid project: {error:?}"))?;
    if library::trash_path(&project.id)?.is_file() {
        return Err("This project is in Trash. Restore it before saving.".into());
    }
    let previous = live::before_save();
    let active_path = project_path();
    let library_path = project_file_path(&project.id)?;
    // A client may still hold the draft flag after the first successful save.
    // Once there is real content or a durable file, never hide this project.
    let promoted = library::promote(project, library_path.is_file());
    let project = promoted.as_ref().unwrap_or(project);
    if library_path != active_path && (library_path.is_file() || promoted.is_some()) {
        save_project(&library_path, project)?;
    }
    let patch = live::patch(project, layer);
    save_project(&active_path, project)?;
    live::changed(Some(project), patch, Some(&previous));
    Ok(())
}

fn ensure_active_project_in_library() -> Result<Project, String> {
    let mut project = active_project()?;
    if library::placeholder(&project) {
        return Ok(project);
    }
    if library::trash_path(&project.id)?.is_file() {
        return Err("Restore this project from Trash first.".into());
    }
    let existing_path = project_file_path(&project.id);
    if let Ok(path) = &existing_path {
        if path.is_file() {
            if load_project(path).is_ok_and(|existing| existing.id == project.id) {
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
        "duration_frames":project.duration_frames,
        "bytes":fs::metadata(path).map(|m|m.len()).unwrap_or(0),
        "cover":crate::app::cover(project),
        "template":project.metadata.get("exoalign.library.template").and_then(Value::as_bool).unwrap_or(false),
        "element":project.metadata.get("exoalign.library.element").and_then(Value::as_bool).unwrap_or(false),
        "active": project.id == active_id,
        "shared_session": shared_session
    })
}

pub(crate) fn ui_projects() -> Result<Value, String> {
    let _guard = session_lock()?;
    let mut list = list_projects()?;
    // The library already includes all edits through this revision.
    list["sync"] = live::update("")["sync"].take();
    Ok(list)
}

pub(crate) fn list_projects() -> Result<Value, String> {
    let active = active_project();
    let active_id = active.as_ref().map(|p| p.id.as_str()).unwrap_or("");
    let directory = projects_dir();
    fs::create_dir_all(&directory).map_err(|error| {
        format!(
            "cannot create project library {}: {error}",
            directory.display()
        )
    })?;
    let mut projects = storage::summaries(&directory, active_id)?;
    if let Ok(active) = &active {
        if !library::placeholder(active)
            && !projects.iter().any(|entry| entry["id"] == active.id)
            && !library::trash_path(&active.id)?.is_file()
        {
            projects.push(project_summary(active, &project_path(), active_id, true));
        }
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
    let mut result =
        json!({"active_project_id":active_id,"projects":projects,"trash":library::list_trash()?});
    if active.is_err() {
        result["warning"] = json!("Cannot read the last session. Open a saved project to recover.");
    }
    Ok(result)
}

pub(crate) fn create_project(args: &Value) -> Result<Project, String> {
    let draft = args["draft"] == true;
    let auto_size = args["auto_size"] == true;
    let min_size = if auto_size { 1 } else { 64 };
    let title = args
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .ok_or("project title is required")?;
    let width = args
        .get("width")
        .and_then(Value::as_u64)
        .filter(|width| (min_size..=8192).contains(width))
        .ok_or_else(|| format!("project width must be between {min_size} and 8192"))?
        as u32;
    let height = args
        .get("height")
        .and_then(Value::as_u64)
        .filter(|height| (min_size..=8192).contains(height))
        .ok_or_else(|| format!("project height must be between {min_size} and 8192"))?
        as u32;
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
    if args["element"] == true {
        project
            .metadata
            .insert("exoalign.library.element".into(), true.into());
    }
    if let Some(bg) = args.get("background") {
        let color: [u8; 4] = serde_json::from_value(bg.clone())
            .map_err(|_| "Project background needs four RGBA bytes")?;
        project
            .metadata
            .insert("exoalign.background".into(), json!(color));
    }
    if auto_size {
        project
            .metadata
            .insert("exoalign.auto_size".into(), true.into());
    }
    project.duration_frames = u64::from(fps) * 16;
    if draft {
        project.metadata.insert(library::DRAFT.into(), true.into());
    }
    preserve_session(draft)?;
    if !draft {
        save_project(&project_file_path(&project.id)?, &project)?;
    }
    store_project(&project)?;
    Ok(project)
}

pub(crate) fn open_project_from_library(id: &str) -> Result<Project, String> {
    if let Ok(current) = active_project() {
        if current.id == id && !library::trash_path(id)?.is_file() {
            return Ok(current);
        }
    }
    let path = project_file_path(id)?;
    let project = load_project(&path).map_err(|error| format!("cannot open project: {error}"))?;
    if project.id != id {
        return Err("project library entry does not match its id".into());
    }
    preserve_session(false)?;
    store_project(&project)?;
    Ok(project)
}

pub(crate) fn import_project(mut project: Project) -> Result<Project, String> {
    project
        .validate()
        .map_err(|error| format!("invalid project: {error:?}"))?;
    let unpack = project.metadata.remove(crate::archive::UNPACK) == Some(Value::Bool(true));
    if unpack || !library::blank(&project) {
        project.metadata.remove(library::DRAFT);
    }
    preserve_session(library::placeholder(&project))?;
    project.id = new_id("project");
    if unpack {
        storage::unpack(&project)?;
    } else if !library::placeholder(&project) {
        save_project(&project_file_path(&project.id)?, &project)?;
    }
    store_project(&project)?;
    Ok(project)
}

fn tool_catalog() -> Value {
    let mut list = json!([
        {"name":"assets_list","description":"List installed effect and font assets by category.","inputSchema":{"type":"object","properties":{"category":{"type":"string","enum":["effects","fonts"]},"query":{"type":"string"}},"required":["category"]}},
        {"name":"effect_inspect","description":"Read an installed effect definition by its relative JSON path.","inputSchema":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}},
        {"name":"project_get","description":"Read the active ExoAlight project and its editor layers.","inputSchema":{"type":"object","properties":{}}},
        {"name":"project_set_title","description":"Set the active project title.","inputSchema":{"type":"object","properties":{"title":{"type":"string"}},"required":["title"]}},
        {"name":"layer_add","description":"Insert above earlier shots. Defaults from playhead to project end. Supply start_frame and exclusive end_frame or finish each shot with scene_cut. Use shape with vector contours for vector drawing, drawing with strokes for freehand, text for titles, group for an empty group, null for a controller or camera.","inputSchema":{"type":"object","properties":{"start_frame":{"type":"integer","minimum":0},"end_frame":{"type":"integer","minimum":1},"kind":{"type":"string","enum":["shape","text","drawing","camera","null","group"]},"name":{"type":"string"},"shape":{"type":"string"},"text":{"type":"string"},"vector":{"type":"object"},"strokes":{"type":"array"},"color":{"type":"array","items":{"type":"integer"},"minItems":4,"maxItems":4}},"required":["kind"]}},
        {"name":"layer_update","description":"Update persisted editor layer properties. Supports fill_mode gradient/media settings, stroke cap/join/trim, separate border settings, shadow, and opacity keyframes/easing. Allowed keys: z, skew_x, skew_y, aspect_lock, vector, strokes, pivot, text_style, transform_keyframes, transform_easing, color_keyframes, speed_keyframes, speed_easing, volume_keyframes, volume_easing, name, shape, text, visible, position, scale, rotation, opacity, opacity_keyframes, opacity_easing, color, fill_mode, gradient_type, gradient_angle, gradient_stops, active_gradient_stop, fill_media_source, fill_media_name, fill_media_fit, blend_mode, stroke_enabled, stroke_color, stroke_width, stroke_cap, stroke_join, stroke_start, stroke_end, border_added, border_enabled, border_color, border_width, border_position, border_shadow_keyframes, border_shadow_easing, shadow_enabled, shadow_color, shadow_size, shadow_alpha, start_sec, end_sec, speed, volume, muted_audio. Numeric values and enums are validated; fill media sources must be built-in patterns or image data URLs.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"},"properties":{"type":"object","description":"Layer properties to update; allowed keys are listed in the tool description."}},"required":["layer_id","properties"]}},
        {"name":"layer_delete","description":"Delete a layer from the active project.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"}},"required":["layer_id"]}},
        {"name":"layer_duplicate","description":"Duplicate a layer with a new ID.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"}},"required":["layer_id"]}},
        {"name":"layer_split","description":"Split at a project frame or the playhead, preserving media source offsets.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"},"frame":{"type":"integer","minimum":0}},"required":["layer_id"]}},
        {"name":"timeline_set_playhead","description":"Set the active project playhead in frames.","inputSchema":{"type":"object","properties":{"frame":{"type":"integer","minimum":0}},"required":["frame"]}},
        {"name":"layer_effect_add","description":"Apply catalog defaults or preset code. Reuses an existing instance of that effect on this layer.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"},"effect_type":{"type":"string"},"parameters":{"type":"object"},"preset":{"type":"string"},"keyframes":{"type":"object"}},"required":["layer_id","effect_type"]}},
        {"name":"layer_effect_remove","description":"Remove an effect from a layer.","inputSchema":{"type":"object","properties":{"layer_id":{"type":"string"},"effect_id":{"type":"string"}},"required":["layer_id","effect_id"]}}
    ]);
    for t in list.as_array_mut().unwrap() {
        t["inputSchema"]["additionalProperties"] = false.into();
    }
    list.as_array_mut().unwrap().extend(catalog::extra());
    list.as_array_mut().unwrap().extend(transfer::tools());
    list
}

const EDITING_SKILL: &str = include_str!("../../mcp/skills/SKILL.md");
const GALLERY_SKILL: &str = include_str!("../../mcp/skills/gallery.md");
const MEDIA_SKILL: &str = include_str!("../../mcp/docs/transfer.md");
const CUTS_SKILL: &str = include_str!("../../mcp/skills/cuts.md");
const EDITING_INSTRUCTIONS: &str = "Always check media_list and skill_read topic media first. For requested sound, inspect original has_audio, insert the track with audio_track_add or separate an existing video with audio_extract. Verify audio in a temporary MP4 before delivery. For motion edits read skill_read topic cuts. Build timed shots in chronological order. Finish each shot with scene_cut or precise layer ranges and real native effects. Keep continuous audio separate. Group only for shared movement or organization. Before delivery run timeline_review and verify visible FX with project_preview compare_layer_id. Before editing, call skill_read with topic editing or read /mcp/skills/ via resources/read. Study skill_read topic gallery for a worked example. Read tools/list and /mcp/docs for schemas. Check media_list for existing imports. To inspect originals request project_export with format zip and project_id, then download in order. Build editable motion graphics from native shape, vector, drawing, text and group layers. Never substitute a generated composite, a whole slide per image, baked-in titles or a preview render for an editable design. Isolated artwork and user footage are fine. Choose purposeful rendered effects via effect_list preview_supported=true and effect_get, apply layer_effect_add and inspect project_preview PNGs before and after at the same frame. Fix layout and check motion with a temporary project_export.";

fn guide(port: u16) -> String {
    use std::fmt::Write;
    let mut guide = include_str!("../../mcp/docs/guide.md").replace("{port}", &port.to_string());
    guide.push_str(MEDIA_SKILL);
    let tools = tool_catalog();
    let tools = tools.as_array().unwrap();
    writeln!(guide, "\n## Tool reference ({} tools)\n", tools.len()).unwrap();
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        writeln!(
            guide,
            "### {name}\n\n{}\n\nInput schema\n```json\n{}\n```\n",
            tool["description"].as_str().unwrap(),
            tool["inputSchema"]
        )
        .unwrap();
    }
    guide
}

fn safe_asset_path(relative: &str) -> Option<&Path> {
    let path = Path::new(relative);
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return None;
    }
    Some(path)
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
    // Packaged apps have no checkout. Only scan disk for an explicit asset override.
    let Some(root) = env::var_os("EXOALIGN_ROOT").map(PathBuf::from) else {
        let mut found: Vec<String> = if category == "effects" {
            crate::state::bundled_catalog()?
                .definitions
                .iter()
                .map(|def| format!("effects/{}.json", def.key))
                .collect()
        } else {
            crate::theme::TYPEFACES
                .iter()
                .map(|(face, _)| {
                    let stem = if *face == "Lora" {
                        "Lora-Variable"
                    } else {
                        *face
                    };
                    format!("fonts/{stem}.ttf")
                })
                .collect()
        };
        if !query.is_empty() {
            found.retain(|name| name.to_lowercase().contains(&query));
        }
        found.sort_unstable();
        return Ok(json!({"category": category, "count": found.len(), "assets": found}));
    };
    let base = root.join(category);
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
                .strip_prefix(&root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            if !query.is_empty() && !rel.to_lowercase().contains(&query) {
                continue;
            }
            let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let is_effect_definition = category == "effects"
                && extension == "json"
                && !path.starts_with(root.join("effects/i18n"));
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
    let key = relative
        .strip_prefix("effects/")
        .and_then(|name| name.strip_suffix(".json"))
        .ok_or("path must name an effects/*.json file")?;
    let path = safe_asset_path(relative).ok_or("invalid relative path")?;
    let Some(root) = env::var_os("EXOALIGN_ROOT") else {
        return crate::state::bundled_catalog()?
            .get(key)
            .map(|def| def.raw.clone())
            .ok_or_else(|| format!("unknown bundled effect: {relative}"));
    };
    let text = fs::read_to_string(Path::new(&root).join(path))
        .map_err(|e| format!("cannot read effect definition: {e}"))?;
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

fn layer_mut<'a>(layers: &'a mut [Value], id: &str) -> Option<&'a mut Value> {
    for layer in layers {
        if layer["id"] == id {
            return Some(layer);
        }
        if let Some(found) = layer
            .get_mut("children")
            .and_then(Value::as_array_mut)
            .and_then(|children| layer_mut(children, id))
        {
            return Some(found);
        }
    }
    None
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
    let end = args["end_frame"]
        .as_u64()
        .unwrap_or(project.duration_frames);
    let frame = args["start_frame"].as_u64().unwrap_or_else(|| {
        project
            .metadata
            .get(PLAYHEAD_KEY)
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .min(project.duration_frames.saturating_sub(1))
    });
    if frame >= end || end > project.duration_frames {
        return Err("Require 0 <= start_frame < end_frame <= project duration".into());
    }
    let duration = end as f64 / fps;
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
        "id": crate::state::unique_id("layer"), "name": name, "kind": kind, "is_group": kind=="group", "visible": true,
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
    for (key, expected) in [("vector", "shape"), ("strokes", "drawing")] {
        if let Some(payload) = args.get(key) {
            if kind != expected {
                return Err(format!("{key} requires kind {expected}"));
            }
            layer[key] = payload.clone();
        }
    }
    serde_json::from_value::<crate::state::Layer>(layer.clone())
        .map_err(|e| format!("Invalid layer: {e}"))?;
    let layers = layers_mut(&mut project)?;
    layers.insert(0, layer.clone());
    store_project(&project)?;
    Ok(
        json!({"layer":layer,"project_id":project.id,"start_frame":frame,"end_frame":end,"next_step":"Finish each shot with scene_cut or layer_effect_add. Check timeline_review and project_preview with compare_layer_id."}),
    )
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
    let aspect = project.width as f32 / project.height.max(1) as f32;
    let result = {
        let layers = layers_mut(&mut project)?;
        let layer = layer_mut(layers, id).ok_or_else(|| format!("layer not found: {id}"))?;
        let before = serde_json::from_value::<crate::state::Layer>(layer.clone())
            .map_err(|e| e.to_string())?
            .pose();
        for (key, value) in properties {
            let number_in = |range: std::ops::RangeInclusive<f64>| {
                value
                    .as_f64()
                    .is_some_and(|number| number.is_finite() && range.contains(&number))
            };
            let valid = match key.as_str() {
                "z" | "skew_x" | "skew_y" => number_in(-1000000.0..=1000000.0),
                "aspect_lock" => value.is_boolean(),
                "text_style" | "pivot" | "vector" | "strokes" | "speed_easing"
                | "volume_easing" | "transform_easing" => true, // typed Layer decoding below
                "transform_keyframes"
                | "color_keyframes"
                | "volume_keyframes"
                | "speed_keyframes" => value.as_array().is_some_and(|a| {
                    a.iter().all(|k| {
                        k["time_sec"].as_f64().is_some_and(|t| t >= 0.)
                            && match key.as_str() {
                                "volume_keyframes" => k["value"]
                                    .as_f64()
                                    .is_some_and(|v| (0.0..=200.).contains(&v)),
                                "speed_keyframes" => k["value"]
                                    .as_f64()
                                    .is_some_and(|v| (0.25..=4.).contains(&v)),
                                _ => true,
                            }
                    })
                }),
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
        let mut edited = serde_json::from_value::<crate::state::Layer>(layer.clone())
            .map_err(|e| format!("invalid layer properties: {e}"))?;
        if edited.pose() != before && (!edited.children.is_empty() || !edited.strokes.is_empty()) {
            edited.transform_contents(before, aspect);
            layer["children"] = json!(edited.children);
            layer["strokes"] = json!(edited.strokes);
        }
        layer.clone()
    };
    sync_media_layer(&mut project, id, &result);
    store_change(&project, Some(&result))?;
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
        clip.playback_speed = exoalight_shared::project::Rational {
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

fn call_tool(name: &str, args: &Value) -> Result<Value, String> {
    static TOOLS: std::sync::LazyLock<Value> = std::sync::LazyLock::new(tool_catalog);
    let schema = &TOOLS
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .ok_or_else(|| format!("unknown tool: {name}"))?["inputSchema"];
    catalog::validate(schema, args, "arguments")?;
    if matches!(name, "editor_view" | "home_navigate" | "layer_select")
        && args.to_string().len() > 65536
    {
        return Err("UI request too large".into());
    }
    let _guard = match name {
        "skill_read" | "timeline_review" | "assets_list" | "effect_inspect" | "effect_list"
        | "effect_get" | "home_navigate" | "project_get" | "editor_get" | "editor_view"
        | "layer_list" | "layer_get" | "frame_preview" | "project_preview" | "layer_locate"
        | "layer_select" | "template_list" | "template_download" | "media_upload"
        | "media_import" | "export_download" | "export_status" | "export_discard" => None,
        _ => Some(session_lock()?),
    };
    match name {
        "skill_read" => {
            let topic = args["topic"].as_str().unwrap_or("editing");
            Ok(
                json!({"topic":topic, "markdown":match topic {"media"=>MEDIA_SKILL,"cuts"=>CUTS_SKILL,"gallery"=>GALLERY_SKILL,_=>EDITING_SKILL}}),
            )
        }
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
        "timeline_set_playhead" => timeline_set_playhead(args),
        name if transfer::handles(name) => transfer::call(name, args),
        _ => workspace::call(name, args),
    }
}

/// Use the same MCP operations and persistent project library without opening a socket.
pub fn run_stdio() -> std::io::Result<()> {
    use std::io::BufRead;
    let port = configured_port()?;
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        let count = (&mut input)
            .take(MAX_BODY as u64 + 1)
            .read_until(b'\n', &mut line)?;
        if count == 0 {
            return Ok(());
        }
        if count > MAX_BODY {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "MCP request exceeds 64 MiB",
            ));
        }
        let response = match serde_json::from_slice(&line) {
            Ok(v) => rpc(v, port),
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(reply) = response {
            serde_json::to_writer(&mut output, &reply)?;
            writeln!(output)?;
            output.flush()?;
        }
    }
}

fn rpc(request: Value, port: u16) -> Option<Value> {
    rpc_response(request, port, false)
}

fn rpc_response(request: Value, port: u16, remote: bool) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = &request["params"];
    let docs_url = format!("http://localhost:{port}/mcp/docs");
    let skills_url = format!("http://localhost:{port}/mcp/skills/");
    let gallery_url = format!("{skills_url}gallery");
    let media_url = format!("{skills_url}media");
    let cuts_url = format!("{skills_url}cuts");
    let result = match method {
        "initialize" => Some(
            json!({"protocolVersion":"2025-03-26","instructions":format!("{EDITING_INSTRUCTIONS} Start with home_get or editor_get before changing the shared project."),"capabilities":{"tools":{"listChanged":false},"resources":{"listChanged":false}},"serverInfo":{"name":"exoalign-local","version":env!("CARGO_PKG_VERSION")}}),
        ),
        "notifications/initialized" | "notifications/cancelled" => None,
        "ping" => Some(json!({})),
        "resources/list" => Some(
            json!({"resources":[{"uri":docs_url,"name":"ExoAlight MCP guide","description":"Home, editing, effects, previews and all tool schemas","mimeType":"text/plain"},
                {"uri":skills_url,"name":"Editable motion design","description":"Read first. Native layers, real text, effects and visual review","mimeType":"text/markdown"},
                {"uri":gallery_url,"name":"Gallery walkthrough","description":"Build and review an editable gallery scene from scratch","mimeType":"text/markdown"},
                {"uri":cuts_url,"name":"Timed shots and effects","description":"Frame cuts, optional groups and visual effect checks","mimeType":"text/markdown"},
                {"uri":media_url,"name":"Media and audio","description":"Upload, persist, extract and check the soundtrack","mimeType":"text/markdown"}]}),
        ),
        "resources/templates/list" => Some(json!({"resourceTemplates":[]})),
        "resources/read" if params["uri"] == docs_url => {
            Some(json!({"contents":[{"uri":docs_url,"mimeType":"text/plain","text":guide(port)}]}))
        }
        "resources/read"
            if params["uri"] == skills_url
                || params["uri"] == gallery_url
                || params["uri"] == cuts_url
                || params["uri"] == media_url =>
        {
            let text = if params["uri"] == media_url {
                MEDIA_SKILL
            } else if params["uri"] == cuts_url {
                CUTS_SKILL
            } else if params["uri"] == gallery_url {
                GALLERY_SKILL
            } else {
                EDITING_SKILL
            };
            Some(json!({"contents":[{"uri":params["uri"],"mimeType":"text/markdown","text":text}]}))
        }
        "resources/read" => Some(json!({"__error":{"code":-32002,"message":"resource not found"}})),
        "tools/list" => Some(json!({"tools":tool_catalog()})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let empty = json!({});
            let args = params.get("arguments").unwrap_or(&empty);
            let response = live::run(name, args);
            let response = if remote {
                tunnel::client_result(name, response)
            } else {
                response
            };
            Some(match response {
                Ok(mut metadata) if name == "project_preview" => {
                    // Hand pixels to vision clients once, outside both text and structured JSON.
                    let image = metadata.as_object_mut()?.remove("image")?;
                    let mut reply = json!({"content":[{"type":"text","text":metadata.to_string()}],
                        "structuredContent":metadata,"isError":false});
                    reply["content"].as_array_mut()?.push(image);
                    reply
                }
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
    stream: &mut impl Write,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn project_response(
    stream: &mut impl Write,
    status: &str,
    snapshot: (Project, String),
) -> std::io::Result<()> {
    let (project, tag) = snapshot;
    match serde_json::to_vec(&project) {
        Ok(body) => {
            write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nETag: \"{tag}\"\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n", body.len())?;
            stream.write_all(&body)
        }
        Err(e) => respond(
            stream,
            "500 Internal Server Error",
            "text/plain",
            e.to_string().as_bytes(),
        ),
    }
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

fn handle(stream: TcpStream, port: u16, waiting: &mut live::Waiters) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(std::time::Duration::from_secs(5)))?;
    serve_request(stream, port, None, |s, generation| {
        s.set_nonblocking(true)?;
        waiting.hold(s, generation)
    })
}

#[cfg(test)]
fn serve_http(stream: impl Read + Write, port: u16) -> std::io::Result<()> {
    serve_request(stream, port, None, |mut s, _| {
        respond(&mut s, "200 OK", "application/json", b"null")
    })
}

fn serve_request<S: Read + Write>(
    mut stream: S,
    port: u16,
    gateway: Option<(&str, &AtomicBool)>,
    hold: impl FnOnce(S, u64) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut request = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut expected = None;
    let started = std::time::Instant::now();
    loop {
        if let Some((_, stop)) = gateway {
            if stop.load(Ordering::Acquire) || started.elapsed().as_secs() >= 8 {
                return Ok(());
            }
        }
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
        if let Some(total) = expected {
            if request.len() >= total {
                break;
            }
            continue;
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
            if let Some((key, _)) = gateway {
                if tunnel::private_route(&headers, key).is_none() {
                    return respond(
                        &mut stream,
                        "401 Unauthorized",
                        "text/plain",
                        b"Private MCP link required",
                    );
                }
                if length > 1024 * 1024 {
                    return respond(
                        &mut stream,
                        "413 Payload Too Large",
                        "text/plain",
                        b"Remote requests are limited to 1 MiB",
                    );
                }
            }
            if header_end > 16 * 1024
                || length > MAX_BODY
                || (length > 65536
                    && headers
                        .split_whitespace()
                        .nth(1)
                        .is_some_and(|s| s.split('?').next() == Some("/api/view")))
            {
                return respond(
                    &mut stream,
                    "413 Payload Too Large",
                    "text/plain",
                    b"invalid or oversized request",
                );
            }
            let total = header_end + 4 + length;
            if request.len() >= total {
                break;
            }
            expected = Some(total);
        } else if request.len() > 16 * 1024 {
            return respond(
                &mut stream,
                "413 Payload Too Large",
                "text/plain",
                b"request headers too large",
            );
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
    if gateway.is_none() && !valid_host(&headers, port) {
        return respond(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            b"Host must be localhost",
        );
    }
    let mut request_parts = headers.lines().next().unwrap_or("").split_whitespace();
    let method = request_parts.next().unwrap_or("");
    let mut route = request_parts
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");
    if let Some((key, stop)) = gateway {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        let Some(private_route) = tunnel::private_route(&headers, key) else {
            return respond(
                &mut stream,
                "401 Unauthorized",
                "text/plain",
                b"Private MCP link required",
            );
        };
        route = private_route;
        if !matches!(
            (method, route),
            ("POST", "/mcp" | "/mcp/")
                | (
                    "GET",
                    "/mcp/docs"
                        | "/mcp/docs/"
                        | "/mcp/skills"
                        | "/mcp/skills/"
                        | "/mcp/skills/gallery"
                        | "/mcp/skills/gallery/"
                        | "/mcp/skills/media"
                        | "/mcp/skills/media/"
                        | "/mcp/skills/cuts"
                        | "/mcp/skills/cuts/"
                        | "/mcp/templates"
                        | "/mcp/templates/"
                        | "/mcp/templates/magnetic-illit.zip"
                )
        ) {
            return respond(
                &mut stream,
                "405 Method Not Allowed",
                "text/plain",
                b"Use POST /mcp",
            );
        }
    }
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
        (_, "/api/storage" | "/api/elements")=>exports::request(&mut stream,method,route,body),
        _ if route.starts_with("/api/exports/") =>exports::request(&mut stream,method,route,body),
        ("POST","/api/view") => {
            let generation=live::generation();
            let report=serde_json::from_slice::<Value>(body);
            let wait=report.as_ref().is_ok_and(|r|r["wait"]==true && r["sync"].is_string());
            match report.map_err(|e|e.to_string()).and_then(poll_view) {
                Ok(Value::Null) if wait => hold(stream,generation),
                Ok(reply)=>respond(&mut stream,"200 OK","application/json",reply.to_string().as_bytes()),
                Err(e)=>respond(&mut stream,"400 Bad Request","application/json",json!({"error":e}).to_string().as_bytes())
            }
        },
        ("GET", "/api/projects") => match ui_projects() {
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
            match snapshot(|| create_project(&args)) {
                Ok(project) => project_response(&mut stream, "201 Created", project),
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
            match snapshot(|| open_project_from_library(id)) {
                Ok(project) => project_response(&mut stream, "200 OK", project),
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
            match snapshot(|| import_project(project)) {
                Ok(project) => project_response(&mut stream, "201 Created", project),
                Err(error) => respond(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain; charset=utf-8",
                    error.as_bytes(),
                ),
            }
        }
        ("GET", "/api/project") => match snapshot(active_project) {
            Ok(project) => project_response(&mut stream, "200 OK", project),
            Err(error) => respond(
                &mut stream,
                "500 Internal Server Error",
                "text/plain; charset=utf-8",
                error.as_bytes(),
            ),
        },
        ("PUT", "/api/project") => match serde_json::from_slice::<Project>(body) {
            Ok(project) => {
                let base = headers.lines().find_map(|line| {
                    let (key,value) = line.split_once(':')?;
                    key.eq_ignore_ascii_case("if-match").then(|| value.trim().trim_matches('"'))
                }).unwrap_or("");
                match save_session(&project,base) {
                    Ok(Some(document)) => respond(&mut stream,"200 OK","application/json",json!({"saved":true,"document":document}).to_string().as_bytes()),
                    Ok(None) => respond(&mut stream,"412 Precondition Failed","text/plain",b"Shared project changed"),
                    Err(error) => respond(&mut stream,"400 Bad Request","text/plain; charset=utf-8",error.as_bytes()),
                }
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
            let empty=json!({});
            let args = request.get("arguments").unwrap_or(&empty);
            let result = if request["source"] == "ui" {
                call_tool(name,args)
            } else {
                live::run(name,args)
            };
            match result {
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
            br#"{"name":"ExoAlight local MCP","endpoint":"POST /mcp/","transport":"JSON-RPC 2.0","tools":"/mcp/tools","docs":"/mcp/docs","skills":"/mcp/skills/"}"#,
        ),
        ("GET", "/mcp/templates" | "/mcp/templates/") => respond(
            &mut stream, "200 OK", "application/json",
            json!({"templates":[{"id":"magnetic-illit","title":"Magnetic • ILLIT","url":if gateway.is_some() { "templates/magnetic-illit.zip" } else { "/mcp/templates/magnetic-illit.zip" },"bytes":crate::templates::MAGNETIC.len()}]}).to_string().as_bytes(),
        ),
        ("GET", "/mcp/templates/magnetic-illit.zip") => respond(
            &mut stream, "200 OK", "application/zip", crate::templates::MAGNETIC,
        ),
        ("GET", "/mcp/skills" | "/mcp/skills/") => respond(
            &mut stream, "200 OK", "text/markdown; charset=utf-8", EDITING_SKILL.as_bytes(),
        ),
        ("GET", "/mcp/skills/media" | "/mcp/skills/media/") => respond(
            &mut stream, "200 OK", "text/markdown; charset=utf-8", MEDIA_SKILL.as_bytes(),
        ),
        ("GET", "/mcp/skills/cuts" | "/mcp/skills/cuts/") => respond(
            &mut stream, "200 OK", "text/markdown; charset=utf-8", CUTS_SKILL.as_bytes(),
        ),
        ("GET", "/mcp/skills/gallery" | "/mcp/skills/gallery/") => respond(
            &mut stream, "200 OK", "text/markdown; charset=utf-8", GALLERY_SKILL.as_bytes(),
        ),
        ("GET", "/mcp/docs") | ("GET", "/mcp/docs/") => respond(
            &mut stream, "200 OK", "text/plain; charset=utf-8", guide(port).as_bytes(),
        ),
        ("GET", "/mcp/tools") | ("GET", "/mcp/tools/") => respond(
            &mut stream,
            "200 OK",
            "application/json",
            &tool_catalog().to_string().into_bytes(),
        ),
        ("POST", "/mcp") | ("POST", "/mcp/") => {
            let parsed = serde_json::from_slice::<Value>(body);
            let response = match parsed {
                Ok(request) if gateway.is_some() => tunnel::remote_rpc(request,port),
                Ok(request) => rpc(request,port),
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
        ("GET", _) => respond(
            &mut stream,
            "404 Not Found",
            "application/json",
            br#"{"error":"Unknown endpoint","docs":"/mcp/docs"}"#,
        ),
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

fn serve(listener: TcpListener, port: u16, shutdown: &AtomicBool) -> std::io::Result<()> {
    let address = listener.local_addr()?;
    eprintln!("ExoAlight MCP listening on http://{address}/mcp");
    let mut waiting = live::Waiters::default();
    while !shutdown.load(Ordering::Acquire) {
        waiting.flush();
        match listener.accept() {
            Ok((stream, _)) => {
                if let Err(error) = handle(stream, port, &mut waiting) {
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
    pub(crate) fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Release);
    }

    pub(crate) fn start(port: u16) -> std::io::Result<Self> {
        let listener = bind_local_listener(port)?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let server_shutdown = Arc::clone(&shutdown);
        let thread = thread::Builder::new()
            .name("exoalight-mcp".to_owned())
            .spawn(move || serve(listener, port, &server_shutdown))?;
        Ok(Self {
            shutdown,
            thread: Some(thread),
        })
    }
}

impl Drop for EmbeddedServer {
    fn drop(&mut self) {
        self.shutdown();
        if let Some(thread) = self.thread.take() {
            match thread.join() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => eprintln!("MCP listener stopped with an error: {error}"),
                Err(_) => eprintln!("MCP listener thread panicked during shutdown"),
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
            eprintln!("Reusing the existing ExoAlight MCP API on 127.0.0.1:{port}.");
            Ok((port, None))
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
pub(crate) use tests::{offline::invoke as test_mcp, with_temporary_library};

#[cfg(test)]
mod tests {
    use super::*;
    use exoalight_shared::project::{Clip, Rational, Track, TrackKind};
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

    pub(crate) fn with_temporary_library(run: impl FnOnce()) {
        let _lock = ENV_LOCK.lock().unwrap();
        let root = env::temp_dir().join(crate::state::unique_id("bulk-delete"));
        let _env = ProjectEnvironment::set(&root.join("active.json"), Some(&root.join("library")));
        // Restore the environment before propagating a UI assertion failure.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        drop(_env);
        drop(_lock);
        fs::remove_dir_all(root).unwrap();
        if let Err(error) = result {
            std::panic::resume_unwind(error);
        }
    }

    fn response_json(response: &str) -> Value {
        let body = response.split("\r\n\r\n").nth(1).unwrap();
        serde_json::from_str(body).unwrap()
    }

    pub(super) mod offline;

    fn http_request(method: &str, path: &str, body: &str) -> String {
        let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) {
            Ok(listener) => listener,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                return offline::request(method, path, body, "")
            }
            Err(e) => panic!("loopback bind failed: {e}"),
        };
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle(stream, port, &mut live::Waiters::default()).unwrap();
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
    fn native_mcp_stops_with_its_owner() {
        let port = available_port();
        let (_, server) = start_for_native_at(port).unwrap();
        let server = server.expect("native mode should start its own server");
        let response = get_from_running_server(port, "/mcp");
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("ExoAlight local MCP"));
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
        assert!(get_from_running_server(port, "/mcp").contains("ExoAlight local MCP"));
        drop(server);
    }

    #[test]
    fn initialize_and_tools_list_return_mcp_shapes() {
        let initialized = rpc(
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            DEFAULT_PORT,
        )
        .unwrap();
        assert_eq!(
            initialized["result"]["serverInfo"]["name"],
            "exoalign-local"
        );
        let listed = rpc(
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            DEFAULT_PORT,
        )
        .unwrap();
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

        let api_add = http_request(
            "POST",
            "/api/tool",
            r#"{"name":"layer_add","arguments":{"kind":"text","text":"Shared"}} "#,
        );
        assert!(api_add.starts_with("HTTP/1.1 200 OK"));
        let response_body = api_add.split("\r\n\r\n").nth(1).unwrap();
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

        assert_eq!(
            response_json(&http_request("GET", "/api/projects", ""))["projects"],
            json!([])
        );
        call_tool("layer_add", &json!({"kind":"shape","name":"First layer"})).unwrap();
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
    fn native_api_has_no_editor_or_static_file_routes() {
        for path in [
            "/",
            "/index.html",
            "/pkg/exoalign_app.js",
            "/pkg/exoalign_app_bg.wasm",
            "/api/device/id/manifest",
        ] {
            let response = http_request("GET", path, "");
            assert!(response.starts_with("HTTP/1.1 404 Not Found"), "{path}");
            assert_eq!(response_json(&response)["docs"], "/mcp/docs");
        }
        for path in ["/mcp", "/mcp/", "/mcp/docs", "/mcp/tools"] {
            let response = http_request("GET", path, "");
            assert!(response.starts_with("HTTP/1.1 200 OK"), "{path}");
        }
    }

    #[test]
    fn asset_paths_reject_parent_and_absolute_segments() {
        assert!(safe_asset_path("effects/glow.json").is_some());
        assert!(safe_asset_path("effects/../../etc/passwd").is_none());
        assert!(safe_asset_path("/etc/passwd").is_none());
    }

    #[test]
    fn mcp_lists_embedded_fonts_and_resolves_filtered_effect_paths() {
        let fonts = list_assets(&json!({"category":"fonts","query":"LoRA"})).unwrap();
        assert_eq!(fonts["assets"], json!(["fonts/Lora-Variable.ttf"]));
        let list =
            list_assets(&json!({"category":"effects","query":"BrightnessContrast"})).unwrap();
        assert_eq!(list["assets"], json!(["effects/brightnesscontrast.json"]));
        assert_eq!(
            inspect_effect(&json!({"path":list["assets"][0]})).unwrap()["id"],
            "brightnesscontrast"
        );
        assert!(inspect_effect(&json!({"path":"effects/../brightnesscontrast.json"})).is_err());
        assert!(inspect_effect(&json!({"path":"effects/does-not-exist.json"})).is_err());
    }

    #[test]
    fn effect_inspection_validates_bundled_schema() {
        let effect = inspect_effect(&json!({"path":"effects/brightnesscontrast.json"})).unwrap();
        assert_eq!(effect["id"], "brightnesscontrast");
    }
}
