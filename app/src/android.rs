//! NativeActivity runs the same editor. Keep SAF I/O off both UI threads.
use eframe::egui;
use jni::objects::{GlobalRef, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};

#[no_mangle]
fn android_main(activity: android_activity::AndroidApp) {
    if let Err(error) = crate::run_native(activity) {
        eprintln!("ExoAlight startup failed: {error}");
    }
}

static ACTIVITY: Mutex<Option<(Arc<JavaVM>, GlobalRef)>> = Mutex::new(None);

#[no_mangle]
pub extern "system" fn Java_org_exocore_exoalight_EditorActivity_bind(
    env: JNIEnv,
    activity: JObject,
    attach: jni::sys::jboolean,
) {
    if let Ok(mut slot) = ACTIVITY.lock() {
        *slot = if attach == 0 {
            None
        } else {
            env.get_java_vm()
                .ok()
                .zip(env.new_global_ref(activity).ok())
                .map(|(vm, activity)| (Arc::new(vm), activity))
        };
    }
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
