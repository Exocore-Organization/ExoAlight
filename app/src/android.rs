//! NativeActivity runs the same editor. Keep SAF I/O off both UI threads.
pub(crate) mod movie;
use eframe::egui;
use jni::objects::{GlobalRef, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

#[no_mangle]
fn android_main(activity: android_activity::AndroidApp) {
    if let Err(error) = crate::run_native(activity) {
        eprintln!("ExoAlight startup failed: {error}");
    }
}

pub(crate) static SAFE_AREA: Mutex<[i32; 4]> = Mutex::new([0; 4]);

#[no_mangle]
pub extern "system" fn Java_org_exocore_exoalight_EditorActivity_safeArea(
    _env: JNIEnv,
    _activity: JObject,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    if let Ok(mut area) = SAFE_AREA.lock() {
        let next = [left, top, right, bottom];
        if *area != next {
            *area = next;
            drop(area);
            crate::server::repaint_window();
        }
    }
}

static ACTIVITY: Mutex<Option<(Arc<JavaVM>, GlobalRef)>> = Mutex::new(None);
static KEEP_ALIVE: AtomicBool = AtomicBool::new(false);
static STOP_TUNNEL: AtomicBool = AtomicBool::new(false);

#[no_mangle]
pub extern "system" fn Java_org_exocore_exoalight_EditorActivity_bind(
    env: JNIEnv,
    activity: JObject,
    attach: jni::sys::jboolean,
) {
    if let Ok(mut slot) = ACTIVITY.lock() {
        *slot = if attach == 0 {
            if let Ok(mut area) = SAFE_AREA.lock() {
                *area = [0; 4];
            }
            None
        } else {
            env.get_java_vm()
                .ok()
                .zip(env.new_global_ref(activity).ok())
                .map(|(vm, activity)| (Arc::new(vm), activity))
        };
    }
}

#[no_mangle]
pub extern "system" fn Java_org_exocore_exoalight_EditorActivity_keepAliveStopped(
    _env: JNIEnv,
    _activity: JObject,
    explicit_stop: jni::sys::jboolean,
) {
    KEEP_ALIVE.store(false, Ordering::Release);
    if explicit_stop != 0 {
        STOP_TUNNEL.store(true, Ordering::Release);
    }
}

pub(crate) fn take_tunnel_stop() -> bool {
    STOP_TUNNEL.swap(false, Ordering::AcqRel)
}

pub(crate) fn keep_alive_active() -> bool {
    KEEP_ALIVE.load(Ordering::Acquire)
}

// Do not hold ACTIVITY across JNI calls. They may block or re-enter native code.
pub(crate) fn with_activity<T>(
    error: &str,
    call: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let (vm, activity) = ACTIVITY
        .lock()
        .ok()
        .and_then(|a| a.clone())
        .ok_or("Android activity unavailable")?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let result = env.with_local_frame(12, |env| call(env, activity.as_obj()));
    result.map_err(|_| {
        // An exception left pending on the render thread would break later JNI calls.
        let _ = env.exception_clear();
        error.to_owned()
    })
}

pub(crate) fn set_keep_alive(enabled: bool) -> Result<(), String> {
    if enabled {
        STOP_TUNNEL.store(false, Ordering::Release);
    }
    KEEP_ALIVE.store(enabled, Ordering::Release);
    let result = with_activity("Could not change MCP keep-alive", |env, activity| {
        env.call_method(
            activity,
            "setKeepAlive",
            "(Z)V",
            &[JValue::Bool(enabled.into())],
        )?;
        Ok(())
    });
    if result.is_err() {
        KEEP_ALIVE.store(false, Ordering::Release);
    }
    result
}

pub(crate) fn copy_text(text: &str) -> Result<(), String> {
    with_activity("Clipboard unavailable", |env, activity| {
        let text = env.new_string(text)?;
        env.call_method(
            activity,
            "copyText",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&text)],
        )?;
        Ok(())
    })
}

pub(crate) fn open_url(url: &str) -> Result<(), String> {
    with_activity("Could not open GitHub Releases", |env, activity| {
        let url = env.new_string(url)?;
        env.call_method(
            activity,
            "openRelease",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&url)],
        )?;
        Ok(())
    })
}

pub(crate) fn latest_release() -> Result<String, String> {
    with_activity("Could not check for updates", |env, activity| {
        let body = env
            .call_method(activity, "latestRelease", "()Ljava/lang/String;", &[])?
            .l()?;
        let text: String = env.get_string(&JString::from(body))?.into();
        Ok(text)
    })
}

pub(crate) fn check_tunnel(url: &str, token: &str) -> Result<String, String> {
    with_activity("Could not reach the MCP tunnel", |env, activity| {
        let url = env.new_string(url)?;
        let token = env.new_string(token)?;
        let body = env
            .call_method(
                activity,
                "checkTunnel",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&url), JValue::Object(&token)],
            )?
            .l()?;
        let text: String = env.get_string(&JString::from(body))?.into();
        Ok(text)
    })
}

pub struct File {
    pub path: PathBuf,
    // Clean up only the staging directory allocated for this request.
    _batch: Arc<tempfile::TempDir>,
}

fn choose(kind: &str, multiple: bool, folder: &str) -> jni::errors::Result<String> {
    let Some((vm, activity)) = ACTIVITY.lock().ok().and_then(|s| s.clone()) else {
        return Ok("File manager unavailable".into());
    };
    let mut env = vm.attach_current_thread()?;
    let kind = env.new_string(kind)?;
    let folder = env.new_string(folder)?;
    let status = env
        .call_method(
            activity.as_obj(),
            "pick",
            "(Ljava/lang/String;ZLjava/lang/String;)Ljava/lang/String;",
            &[
                JValue::Object(&kind),
                JValue::Bool(multiple.into()),
                JValue::Object(&folder),
            ],
        )?
        .l()?;
    let status = JString::from(status);
    let text: String = env.get_string(&status)?.into();
    Ok(text)
}

pub fn pick(kind: &str, multiple: bool) -> Result<Vec<File>, String> {
    let err = |e: std::io::Error| e.to_string();
    let batch = Arc::new(tempfile::tempdir().map_err(err)?);
    let status = choose(
        kind,
        multiple,
        batch.path().to_str().ok_or("Invalid cache path")?,
    )
    .map_err(|e| e.to_string())?;
    if !status.is_empty() {
        return Err(status);
    }
    let mut files = Vec::new();
    for i in 0..16 {
        let dir = batch.path().join(i.to_string());
        if !dir.is_dir() {
            break;
        }
        let path = dir
            .read_dir()
            .map_err(err)?
            .next()
            .ok_or("Empty selection")?
            .map_err(err)?
            .path();
        files.push(File {
            path,
            _batch: batch.clone(),
        });
    }
    Ok(files)
}

pub enum Import {
    Project,
    Fill(String),
}
type ResultFile = Result<Option<File>, String>;
static IMPORT: Mutex<Option<(Import, mpsc::Receiver<ResultFile>)>> = Mutex::new(None);

pub fn request(ctx: &egui::Context, kind: Import) {
    let mut pending = IMPORT.lock().unwrap();
    if pending.is_some() {
        return;
    }
    let filter = match kind {
        Import::Project => "zip",
        Import::Fill(_) => "image",
    };
    let (tx, rx) = mpsc::channel();
    *pending = Some((kind, rx));
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(pick(filter, false).map(|mut list| list.pop()));
        ctx.request_repaint();
    });
}

pub fn poll() -> Option<(Import, ResultFile)> {
    let mut pending = IMPORT.lock().ok()?;
    let result = match pending.as_ref()?.1.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => return None,
        Err(_) => Err("File picker interrupted".into()),
    };
    Some((pending.take()?.0, result))
}

/// Called by the background save/export worker only, never the activity UI.
pub(crate) fn publish_export(path: &std::path::Path, name: &str) -> Result<PathBuf, String> {
    let result: String = with_activity("Cannot save to DCIM/ExoAlight", |env, activity| {
        let path = env.new_string(path.to_string_lossy())?;
        let name = env.new_string(name)?;
        let answer = env
            .call_method(
                activity,
                "publishExport",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[(&path).into(), (&name).into()],
            )?
            .l()?;
        let text: String = env.get_string(&JString::from(answer))?.into();
        Ok(text)
    })?;
    match result.strip_prefix('!') {
        Some(e) => Err(e.into()),
        None => Ok(PathBuf::from(result)),
    }
}
