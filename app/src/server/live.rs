//! Change notifications for the existing view bridge. Never queue projects,
//! retain request bodies, or spawn a thread per tab.
use super::*;
use std::sync::Mutex;
use std::time::{Duration, Instant};

static GENERATION: AtomicU64 = AtomicU64::new(1);
static LATEST: Mutex<Option<Change>> = Mutex::new(None);

struct Change {
    stamp: String,
    serial: u64,
    epoch: u64,
    summary: Option<Value>,
    patch: Option<Value>,
    layer_base: u64,
    seek: Option<(u64, u64)>,
    action: Option<(&'static str, Instant)>,
}

pub(crate) fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

// The native window owns its context. Closing it leaves no window or GPU
// resources attached to the HTTP server.
static WINDOW: Mutex<std::sync::Weak<eframe::egui::Context>> = Mutex::new(std::sync::Weak::new());

pub(crate) fn watch_window(ctx: &Arc<eframe::egui::Context>) {
    *WINDOW.lock().unwrap() = Arc::downgrade(ctx);
}

pub(super) fn wake() {
    GENERATION.fetch_add(1, Ordering::Release);
    repaint_window();
}

pub(crate) fn repaint_window() {
    let window = WINDOW.lock().unwrap().upgrade();
    if let Some(ctx) = window {
        ctx.request_repaint();
    }
}

// Also notice atomic file replacements by a native client in another process.
fn file_tag(path: PathBuf) -> String {
    let Ok(meta) = fs::metadata(path) else {
        return "0".into();
    };
    let time = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_nanos());
    // Atomic replacement changes inode even on filesystems with coarse timestamps.
    #[cfg(unix)]
    let id = std::os::unix::fs::MetadataExt::ino(&meta);
    #[cfg(not(unix))]
    let id = 0u64;
    format!("{time:x}-{:x}-{id:x}", meta.len())
}

pub(crate) fn document() -> String {
    file_tag(project_path())
}

fn stamp(doc: &str) -> String {
    format!("{doc}/{}", file_tag(projects_dir()))
}

pub(super) fn before_save() -> String {
    stamp(&document())
}

pub(super) fn changed(project: Option<&Project>, patch: Option<Value>, previous: Option<&str>) {
    // Only a small, bounded project card is retained. A library operation or
    // oversized title falls back to a normal library refresh.
    let summary = project
        .filter(|p| p.title.len() <= 512 && p.id.len() <= 128 && !library::placeholder(p))
        .map(|p| {
            let shared = !project_file_path(&p.id).is_ok_and(|path| path.is_file());
            project_summary(p, &project_path(), &p.id, shared)
        });
    let mut latest = LATEST.lock().unwrap();
    let serial = generation() + 1;
    let epoch = match (&*latest, &summary) {
        (Some(old), Some(row))
            if previous == Some(&old.stamp)
                && old.summary.as_ref().is_some_and(|v| v["id"] == row["id"]) =>
        {
            old.epoch
        }
        _ => serial,
    };
    // An uninterrupted series of writes to the very same layer can be
    // represented by the newest layer alone. Break the chain for any
    // other edit, including a write from a different native process.
    let layer_base = patch
        .as_ref()
        .filter(|p| p["layer"].is_object())
        .and_then(|p| {
            let old = latest.as_ref()?;
            if old.epoch != epoch {
                return None;
            }
            let same = old
                .patch
                .as_ref()
                .is_some_and(|q| q["layer"]["id"] == p["layer"]["id"]);
            Some(if same { old.layer_base } else { old.serial })
        })
        .unwrap_or(serial);
    let seek = patch
        .as_ref()
        .and_then(|v| v["frame"].as_u64())
        .map(|frame| (serial, frame))
        .or_else(|| {
            latest
                .as_ref()
                .filter(|old| old.epoch == epoch)
                .and_then(|old| old.seek)
        });
    *latest = Some(Change {
        stamp: stamp(&document()),
        serial,
        epoch,
        summary,
        patch,
        layer_base,
        seek,
        action: TOOL.get().map(|(label, _)| (label, Instant::now())),
    });
    drop(latest);
    wake();
}

// Scope the label to the server thread and the current tool call. Publish
// it with the write so the native viewer cannot wake before it is ready.
thread_local! {
    static TOOL: std::cell::Cell<Option<(&'static str, Option<&'static str>)>> = const {std::cell::Cell::new(None)};
}

pub(super) fn run(name: &str, args: &Value) -> Result<Value, String> {
    let label = match name {
        "home_navigate" | "editor_view" => return call_tool(name, args),
        "layer_add" => "Layer added",
        "layer_delete" => "Layer removed",
        "layer_move" => "Layers reordered",
        "timeline_set_playhead" => "Playhead moved",
        "timeline_markers" => "Markers updated",
        "project_manage" => "Library updated",
        "camera_settings" => "Camera updated",
        "image_add" => "Image added",
        n if n.starts_with("layer_effect_") || n == "effect_favorite" => "Effect updated",
        n if n.starts_with("layer_") => "Layer updated",
        n if n.starts_with("project_") => "Project updated",
        _ => return call_tool(name, args),
    };
    let field = match name {
        "timeline_set_playhead" => Some("frame"),
        "project_set_title" => Some("title"),
        "layer_update" => Some("layer"),
        _ => None,
    };
    let prior = TOOL.replace(Some((label, field)));
    let result = call_tool(name, args);
    TOOL.set(prior);
    result
}

// Only include a complete, self-contained change. Bound the layer before
// cloning so a single large data URL cannot enter the live state.
pub(super) fn patch(project: &Project, layer: Option<&Value>) -> Option<Value> {
    let field = TOOL.get()?.1?;
    if project.id.len() > 128 || project.title.len() > 512 {
        return None;
    }
    let mut patch = json!({"id":project.id,"base":document()});
    patch[field] = match field {
        "frame" => project.metadata.get(PLAYHEAD_KEY)?.clone(),
        "title" => json!(project.title),
        "layer" => {
            let layer = layer?;
            if !matches!(layer["kind"].as_str(), Some("shape" | "text" | "null"))
                || !layer["source"].is_null()
                || !layer["fill_media_source"].is_null()
                || layer["children"].as_array().is_some_and(|v| !v.is_empty())
                || !project
                    .metadata
                    .get(LAYERS_KEY)?
                    .as_array()?
                    .iter()
                    .any(|l| l["id"] == layer["id"])
                || serde_json::to_writer(std::io::Cursor::new([0u8; 4096]), layer).is_err()
            {
                return None;
            }
            layer.clone()
        }
        _ => return None,
    };
    Some(patch)
}

pub(super) fn update(since: &str) -> Value {
    let doc = document();
    let current = stamp(&doc);
    let latest = LATEST.lock().unwrap();
    let data = latest.as_ref().filter(|v| v.stamp == current);
    let epoch = data.map_or(0, |v| v.epoch);
    let serial = data.map_or(0, |v| v.serial);
    let version = format!("{epoch}/{serial}/{current}");
    if version == since {
        return Value::Null;
    }
    let mut result = json!({"sync":version,"document":doc});
    if let Some(change) = data {
        let mut prev = since.split('/');
        let same_epoch = prev.next().and_then(|v| v.parse::<u64>().ok()) == Some(epoch);
        let seen = prev.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        if let Some(summary) = change.summary.as_ref().filter(|_| same_epoch) {
            result["summary"] = summary.clone();
            if let Some((_, frame)) = change.seek.filter(|(serial, _)| *serial > seen) {
                result["seek"] = frame.into();
            }
        }
        if let Some(patch) = &change.patch {
            let mut patch = patch.clone();
            if same_epoch
                && patch["layer"].is_object()
                && seen >= change.layer_base
                && seen < serial
            {
                if let Some(base) = prev.next() {
                    patch["base"] = base.into()
                }
            }
            result["patch"] = patch;
        }
        if let Some((label, _)) = change
            .action
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(3))
        {
            result["activity"] = label.into();
        }
    }
    result
}

const MAX_WAITERS: usize = 16;
const HOLD: Duration = Duration::from_millis(750);

pub(super) struct Waiters<S = TcpStream>(Vec<(S, u64, Instant)>);

impl<S> Default for Waiters<S> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<S: Write> Waiters<S> {
    pub(super) fn hold(&mut self, mut stream: S, generation: u64) -> std::io::Result<()> {
        if self.0.len() >= MAX_WAITERS {
            return respond(&mut stream, "200 OK", "application/json", b"null");
        }
        self.0.push((stream, generation, Instant::now() + HOLD));
        Ok(())
    }
    pub(super) fn flush(&mut self) {
        self.flush_at(Instant::now());
    }
    pub(super) fn flush_at(&mut self, now: Instant) {
        let current = generation();
        self.0.retain_mut(|(stream, previous, until)| {
            if *previous == current && now < *until {
                return true;
            }
            let body: &[u8] = if *previous == current {
                b"null"
            } else {
                br#"{"wake":true}"#
            };
            // One small, non-blocking reply. A disconnected or stalled tab
            // can retry with its last acknowledged stamp.
            let _ = respond(stream, "200 OK", "application/json", body);
            false
        });
    }
}
