//! The editor and MCP share a single bounded export worker. File names
//! come from the project, never from a client-provided filesystem path.
use super::*;
use crate::export::Format;
use std::sync::Mutex;
mod cache;

struct Ticket {
    id: String,
    progress: u8,
    result: Option<Result<PathBuf, String>>,
    canceled: bool,
    reused: bool,
    preview: bool,
    #[cfg(target_os = "android")]
    public: Option<PathBuf>,
}
static JOBS: Mutex<Vec<Ticket>> = Mutex::new(Vec::new());

pub(crate) fn available() -> Option<u64> {
    let path = projects_dir();
    let dir = path.ancestors().find(|f| f.is_dir())?;
    #[cfg(unix)]
    {
        let info = rustix::fs::statvfs(dir).ok()?;
        u64::from(info.f_bavail).checked_mul(u64::from(info.f_frsize))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let path: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        let mut bytes = 0;
        // SAFETY: path is nul-terminated, bytes is writable, both outlive the call.
        let ok = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                path.as_ptr(),
                &mut bytes,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(bytes)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = dir;
        None
    }
}

pub(crate) fn save_element(element: Project) -> Result<Value, String> {
    let _guard = session_lock()?;
    element_locked(element)
}
pub(super) fn element_locked(mut element: Project) -> Result<Value, String> {
    workspace::embedded_only(&element)?;
    element
        .validate()
        .map_err(|e| format!("Invalid element: {e:?}"))?;
    if library::blank(&element) {
        return Err("Select a media layer first".into());
    }
    element.id = new_id("element");
    element
        .metadata
        .insert("exoalign.library.element".into(), true.into());
    element.metadata.remove(library::DRAFT);
    let path = project_file_path(&element.id)?;
    save_project(&path, &element)?;
    live::changed(None, None, None);
    Ok(json!({"id":element.id,"title":element.title}))
}

fn file_name(name: &str) -> String {
    let clean = name
        .chars()
        .take(56)
        .map(|ch| {
            if ch.is_alphanumeric() || matches!(ch, '-' | '_' | ' ') {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    let base = clean.trim_matches([' ', '_']);
    if base.is_empty() {
        "Project".into()
    } else {
        base.to_owned()
    }
}
fn target(dir: &Path, title: &str, ext: &str) -> Result<PathBuf, String> {
    let name = file_name(title);
    (0..10000)
        .map(|n| {
            dir.join(if n == 0 {
                format!("{name}.{ext}")
            } else {
                format!("{name} ({n}).{ext}")
            })
        })
        .find(|path| path.symlink_metadata().is_err())
        .ok_or("Too many exports with this title".into())
}

fn checked_dir(folder: &str) -> Result<PathBuf, String> {
    let dir = projects_dir().join(folder);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Choose a local exports folder".into());
    }
    Ok(dir)
}

pub(crate) fn save_preview(source: &Path, title: &str) -> Result<PathBuf, String> {
    let cache_dir = cache::directory()?;
    if source.parent() != Some(&cache_dir) || !cache::valid(source) {
        return Err("The preview is no longer available. Export again.".into());
    }
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .ok_or("Missing format")?;
    #[cfg(target_os = "android")]
    return crate::android::publish_export(source, &format!("{}.{ext}", file_name(title)));
    #[cfg(not(target_os = "android"))]
    {
        let dir = checked_dir("Exports")?;
        let dest = target(&dir, title, ext)?;
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        let mut input = fs::File::open(source).map_err(|e| e.to_string())?;
        let copied = std::io::copy(&mut input, &mut file).map_err(|e| e.to_string())?;
        if copied != input.metadata().map_err(|e| e.to_string())?.len() {
            return Err("Incomplete export copy".into());
        }
        file.as_file().sync_all().map_err(|e| e.to_string())?;
        file.persist_noclobber(&dest).map_err(|e| e.to_string())?;
        Ok(dest)
    }
}

fn progress(id: &str, fraction: f32) -> Result<(), String> {
    let mut jobs = JOBS.lock().map_err(|_| "Export list unavailable")?;
    let t = jobs
        .iter_mut()
        .find(|t| t.id == id)
        .ok_or("Missing export")?;
    if t.canceled {
        return Err("Export canceled".into());
    }
    t.progress = (fraction * 99.).round() as u8;
    Ok(())
}

pub(crate) fn cancel(id: &str) {
    if let Ok(mut jobs) = JOBS.lock() {
        if let Some(t) = jobs
            .iter_mut()
            .find(|t| t.id == id && t.preview && t.result.is_none())
        {
            t.canceled = true;
        }
    }
}

fn render(p: Project, format: Format, id: &str, preview: bool) -> Result<PathBuf, String> {
    let ext = match format {
        Format::Project => "zip",
        Format::Mp4 => "mp4",
        Format::Gif => "gif",
        _ => return Err("Choose ZIP, Video or GIF".into()),
    };
    let (dir, p, key) = if preview {
        let dir = cache::directory()?;
        let (p, key) = cache::prepare(p, ext)?;
        progress(id, 0.)?;
        if let Some(hit) = cache::find(&dir, &key, ext) {
            if let Some(t) = JOBS
                .lock()
                .map_err(|_| "Export list unavailable")?
                .iter_mut()
                .find(|t| t.id == id)
            {
                t.reused = true;
            }
            return Ok(hit);
        }
        (dir, p, Some(key))
    } else {
        (checked_dir("Exports")?, p, None)
    };
    let title = p.title.clone();
    let temp = tempfile::Builder::new()
        .prefix(".export-")
        .tempdir_in(&dir)
        .map_err(|e| e.to_string())?;
    let path = temp.path().join(format!("render.{ext}"));
    if format == Format::Project {
        fs::write(&path, crate::archive::zip(&p)?).map_err(|e| e.to_string())?;
    } else {
        crate::export::native::write_frames(p, format, &path, |fraction| progress(id, fraction))?;
    }
    progress(id, 1.)?;
    let size = fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size == 0 {
        return Err("The export file is empty".into());
    }
    let dest = if let Some(key) = key {
        dir.join(format!("{key}-{size}.{ext}"))
    } else {
        target(&dir, &title, ext)?
    };
    // Keep a partial output hidden. Also never overwrite another client's work.
    tempfile::TempPath::try_from_path(path)
        .map_err(|e| e.to_string())?
        .persist_noclobber(&dest)
        .map_err(|e| e.to_string())?;
    if preview {
        cache::prune(&dir, &dest);
    }
    #[cfg(target_os = "android")]
    if !preview {
        // Preserve the private result for the bounded MCP download route.
        let saved = crate::android::publish_export(&dest, &format!("{}.{ext}", file_name(&title)))?;
        if let Some(ticket) = JOBS
            .lock()
            .map_err(|_| "Export list unavailable")?
            .iter_mut()
            .find(|t| t.id == id)
        {
            ticket.public = Some(saved);
        }
    }
    Ok(dest)
}

pub(crate) fn submit_preview(p: Project, kind: &str) -> Result<Value, String> {
    enqueue(p, kind, kind != "zip")
}

pub(crate) fn submit(p: Project, kind: &str) -> Result<Value, String> {
    enqueue(p, kind, false)
}

fn enqueue(p: Project, kind: &str, preview: bool) -> Result<Value, String> {
    let fmt = match kind {
        "zip" => Format::Project,
        "mp4" => Format::Mp4,
        "gif" => Format::Gif,
        _ => return Err("Choose ZIP, Video or GIF".into()),
    };
    p.validate()
        .map_err(|e| format!("Invalid project: {e:?}"))?;
    workspace::embedded_only(&p)?;
    if fmt != Format::Project
        && (p.width > 8192
            || p.height > 8192
            || u64::from(p.width) * u64::from(p.height) > 33_554_432
            || p.duration_frames > 1_000_000)
    {
        return Err("Choose a smaller canvas or shorter export".into());
    }
    let id = new_id("export");
    let mut jobs = JOBS.lock().map_err(|_| "Export list unavailable")?;
    if jobs.iter().any(|j| j.result.is_none()) {
        return Err("An export is already running".into());
    }
    if jobs.len() >= 16 {
        jobs.remove(0);
    }
    jobs.push(Ticket {
        id: id.clone(),
        progress: 0,
        result: None,
        preview,
        reused: false,
        canceled: false,
        #[cfg(target_os = "android")]
        public: None,
    });
    let work = id.clone();
    if let Err(e) = thread::Builder::new()
        .name("exo-export".into())
        .spawn(move || {
            let result = render(p, fmt, &work, preview);
            if let Ok(mut jobs) = JOBS.lock() {
                if let Some(t) = jobs.iter_mut().find(|t| t.id == work) {
                    t.result = Some(result);
                }
            }
        })
    {
        jobs.pop();
        return Err(e.to_string());
    }
    Ok(json!({"id":id,"progress":0}))
}
pub(crate) fn status(id: &str) -> Result<Value, String> {
    let jobs = JOBS.lock().map_err(|_| "Export list unavailable")?;
    let t = jobs
        .iter()
        .find(|t| t.id == id)
        .ok_or("This export is no longer available")?;
    match &t.result {
        Some(Ok(path)) => {
            #[cfg(target_os = "android")]
            let display = t.public.as_ref().unwrap_or(path);
            #[cfg(not(target_os = "android"))]
            let display = path;
            Ok(
                json!({"id":id,"progress":100,"reused":t.reused,"file":display.file_name().unwrap_or_default().to_string_lossy(),"path":display,"bytes":fs::metadata(path).map_err(|e|e.to_string())?.len()}),
            )
        }
        Some(Err(e)) => Err(e.clone()),
        None => Ok(json!({"id":id,"progress":t.progress})),
    }
}
pub(super) fn request(
    stream: &mut impl Write,
    method: &str,
    route: &str,
    body: &[u8],
) -> std::io::Result<()> {
    if method == "GET" {
        if let Some(id) = route
            .strip_prefix("/api/exports/")
            .and_then(|v| v.strip_suffix("/file"))
        {
            let found = JOBS.lock().ok().and_then(|jobs| {
                jobs.iter()
                    .find(|j| j.id == id)?
                    .result
                    .as_ref()?
                    .as_ref()
                    .ok()
                    .cloned()
            });
            if let Some(p) = found.filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_file())) {
                let mut file = fs::File::open(&p)?;
                let ext = p.extension().unwrap_or_default().to_string_lossy();
                let mime = match &*ext {
                    "gif" => "image/gif",
                    "mp4" => "video/mp4",
                    _ => "application/zip",
                };
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"ExoAlight.{ext}\"\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",file.metadata()?.len())?;
                std::io::copy(&mut file, stream)?;
                return Ok(());
            }
            return respond(stream, "404 Not Found", "text/plain", b"File unavailable");
        }
    }
    let result = match (method, route) {
        ("GET", "/api/storage") => Ok(json!({"available":available()})),
        ("POST", "/api/elements") => serde_json::from_slice(body)
            .map_err(|e| e.to_string())
            .and_then(save_element),
        ("POST", path) => serde_json::from_slice(body)
            .map_err(|e| e.to_string())
            .and_then(|p| submit(p, path.trim_start_matches("/api/exports/"))),
        ("GET", path) => status(path.trim_start_matches("/api/exports/")),
        _ => Err("Unsupported action".into()),
    };
    match result {
        Ok(v) => respond(
            stream,
            "200 OK",
            "application/json",
            v.to_string().as_bytes(),
        ),
        Err(e) => respond(stream, "400 Bad Request", "text/plain", e.as_bytes()),
    }
}
