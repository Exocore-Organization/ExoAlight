//! The active document is a compatibility bridge shared with running editors.
//! Long-lived project files are XML. Each restored ZIP owns its own directory.
use super::*;
use crate::archive;
use exoalight_shared::storage as json_store;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, OnceLock},
    time::SystemTime,
};

fn reason(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(super) fn projects_dir() -> PathBuf {
    if let Some(path) = env::var_os("EXOALIGHT_PROJECTS_DIR") {
        return path.into();
    }
    let home = if cfg!(target_os = "android") {
        env::var_os("EXTERNAL_STORAGE").unwrap_or_else(|| "/storage/emulated/0".into())
    } else if cfg!(windows) {
        env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .unwrap_or_else(|| ".".into())
    } else {
        env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .unwrap_or_else(|| ".".into())
    };
    PathBuf::from(home).join("exocore").join("ExoAlight")
}

fn legacy_dir() -> Option<PathBuf> {
    if env::var_os("EXOALIGHT_PROJECTS_DIR").is_some()
        || env::var_os("EXOALIGHT_PROJECT_PATH").is_some()
    {
        return None;
    }
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .or_else(|| env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(".local/share"))
        })
        .map(|p| p.join("exoalight/projects"))
}
pub(super) fn lock_path(dir: &Path) -> PathBuf {
    // An older desktop client may own the original session lock. New installations use the new directory.
    legacy_dir()
        .map(|old| old.join(".session.lock"))
        .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_file()))
        .unwrap_or_else(|| dir.join(".session.lock"))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'-' | b'_'))
}

fn check_dir(dir: &Path) -> Result<bool, String> {
    match dir.symlink_metadata() {
        Ok(m) if m.is_dir() => Ok(true),
        Ok(_) => Err(format!("Invalid project directory {}", dir.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

fn regular(path: &Path) -> Result<bool, String> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(format!("Invalid project document {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) fn document(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err("invalid project id".into());
    }
    let xml = dir.join(format!("{id}.xml"));
    if !check_dir(dir)? || regular(&xml)? {
        return Ok(xml);
    }
    let old = xml.with_extension("exoalign");
    if regular(&old)? {
        return Ok(old);
    }
    let ending = format!(" - {id}");
    for entry in fs::read_dir(dir).map_err(reason)? {
        let entry = entry.map_err(reason)?;
        if entry.file_name().to_string_lossy().ends_with(&ending) && check_dir(&entry.path())? {
            let path = entry.path().join("project.xml");
            if regular(&path)? {
                return Ok(path);
            }
        }
    }
    Ok(xml)
}

pub(super) fn load_project(path: &Path) -> Result<Project, String> {
    if !regular(path)? {
        return Err(format!("Project not found: {}", path.display()));
    }
    if path.extension().is_none_or(|s| s != "xml") {
        return json_store::load_project(path).map_err(reason);
    }
    let file = fs::File::open(path).map_err(reason)?;
    let len = file.metadata().map_err(reason)?.len();
    if len > archive::MAX_XML as u64 {
        return Err("Project XML exceeds 128 MiB".into());
    }
    let mut data = Vec::new();
    data.try_reserve_exact(len as usize).map_err(reason)?;
    file.take(archive::MAX_XML as u64 + 1)
        .read_to_end(&mut data)
        .map_err(reason)?;
    archive::local_xml(&data)
}

pub(super) fn save_project(path: &Path, p: &Project) -> Result<(), String> {
    if path.extension().is_some_and(|s| s == "xml") {
        let bytes = archive::xml(p)?;
        json_store::atomic_write(path, &bytes).map_err(reason)
    } else {
        json_store::save_project(path, p).map_err(reason)
    }
}

// Importing and listing are per-document operations. An unfinished local
// file, a corrupt old save, or a broken folder must never make the rest of
// Home or Trash inaccessible. Leave the original untouched for recovery.
fn for_each_document(
    dir: &Path,
    mut visit: impl FnMut(&fs::DirEntry) -> Result<(), String>,
) -> Result<(), String> {
    if !check_dir(dir)? {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(reason)? {
        match entry {
            Ok(entry) => {
                if let Err(error) = visit(&entry) {
                    eprintln!(
                        "ExoAlight skipped {:?} during library scan: {error}",
                        entry.path()
                    );
                }
            }
            Err(error) => eprintln!("ExoAlight could not list an entry in {dir:?}: {error}"),
        }
    }
    Ok(())
}

// Cache only Home rows, never a Project or its media. Always enumerate the
// directory so a move to Trash or an external deletion is immediately visible.
#[derive(PartialEq)]
struct Stamp {
    bytes: u64,
    modified: SystemTime,
    identity: (u64, u64),
    #[cfg(unix)]
    changed: (i64, i64),
}

fn stamp(path: &Path) -> Option<Stamp> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    let meta = path.symlink_metadata().ok().filter(|m| m.is_file())?;
    #[cfg(unix)]
    let identity = (meta.dev(), meta.ino());
    #[cfg(windows)]
    let identity = {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };
        let file = fs::File::open(path).ok()?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: file and the writable info structure both outlive this call.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return None;
        }
        (
            u64::from(info.dwVolumeSerialNumber),
            u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow),
        )
    };
    #[cfg(not(any(unix, windows)))]
    let identity = (
        meta.created()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos() as u64,
        0,
    );
    Some(Stamp {
        bytes: meta.len(),
        modified: meta.modified().ok()?,
        identity,
        #[cfg(unix)]
        changed: (meta.ctime(), meta.ctime_nsec()),
    })
}

type Rows = HashMap<PathBuf, (Stamp, Value)>;
static HOME: LazyLock<Mutex<[Rows; 2]>> = LazyLock::new(Default::default);
const PER_FOLDER: usize = 128;

pub(super) fn summaries(dir: &Path, active: &str) -> Result<Vec<Value>, String> {
    // Swap the maps between scans. No locks are held while loading a file
    // and entries missing from this scan cannot be carried into the next one.
    let slot = usize::from(dir.ends_with("Trash"));
    let mut prior = std::mem::take(&mut HOME.lock().unwrap_or_else(|e| e.into_inner())[slot]);
    let mut current = Rows::new();
    let mut rows = Vec::new();
    for_each_document(dir, |entry| {
        let ty = entry.file_type().map_err(reason)?;
        let mut path = entry.path();
        let id = if ty.is_file()
            && path
                .extension()
                .is_some_and(|s| s == "xml" || s == "exoalign")
        {
            let Some(id) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| valid_id(s))
            else {
                return Ok(());
            };
            // Respect document()'s precedence if an old sidecar remains.
            if path.extension().is_some_and(|s| s == "exoalign")
                && regular(&path.with_extension("xml"))?
            {
                return Ok(());
            }
            id.to_owned()
        } else if ty.is_dir() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let Some((_, id)) = name.rsplit_once(" - ").filter(|(_, id)| valid_id(id)) else {
                return Ok(());
            };
            path.push("project.xml");
            if !regular(&path)?
                || regular(&dir.join(format!("{id}.xml")))?
                || regular(&dir.join(format!("{id}.exoalign")))?
            {
                return Ok(());
            }
            id.to_owned()
        } else {
            return Ok(());
        };
        let tag = stamp(&path);
        let cached = prior
            .remove(&path)
            .filter(|(old, _)| Some(old) == tag.as_ref());
        let row = if let Some((_, mut row)) = cached {
            row["active"] = Value::Bool(id == active);
            row
        } else {
            let p = load_project(&path)?;
            if p.id != id {
                return Err("Project ID does not match its filename".into());
            }
            if library::placeholder(&p) {
                return Ok(());
            }
            project_summary(&p, &path, active, false)
        };
        if current.len() < PER_FOLDER && row["title"].as_str().is_some_and(|s| s.len() <= 512) {
            if let Some(tag) = tag {
                current.insert(path, (tag, row.clone()));
            }
        }
        rows.push(row);
        Ok(())
    })?;
    HOME.lock().unwrap_or_else(|e| e.into_inner())[slot] = current;
    Ok(rows)
}

// Never overwrite a newer version in the new library, or resurrect an entry
// moved to Trash. A failed first run can safely be repeated.
fn copy_from(old: &Path, new: &Path) -> Result<(), String> {
    for area in ["", "Trash"] {
        let src = old.join(area);
        for_each_document(&src, |e| {
            if !e.file_type().map_err(reason)?.is_file()
                || e.path().extension().is_none_or(|s| s != "exoalign")
            {
                return Ok(());
            }
            let p = load_project(&e.path())?;
            if !valid_id(&p.id)
                || library::placeholder(&p)
                || document(new, &p.id)?.is_file()
                || document(&new.join("Trash"), &p.id)?.is_file()
            {
                return Ok(());
            }
            save_project(&document(&new.join(area), &p.id)?, &p)
        })?;
    }
    Ok(())
}

pub(super) fn copy_previous_library() -> Result<(), String> {
    static COPIED: OnceLock<()> = OnceLock::new();
    if COPIED.get().is_none() {
        if let Some(old) = legacy_dir() {
            if let Err(error) = copy_from(&old, &projects_dir()) {
                // Users can lose access to an old data location independently
                // of the current library. Retry on the next launch.
                eprintln!("ExoAlight could not scan the legacy library {old:?}: {error}");
            }
            let _ = COPIED.set(());
        }
    }
    Ok(())
}

fn folder_title(title: &str) -> String {
    let mut safe = String::new();
    for c in title.trim().chars() {
        if safe.len() + c.len_utf8() > 96 {
            break;
        }
        safe.push(
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '(' | ')') {
                c
            } else {
                '_'
            },
        );
    }
    if safe.chars().any(char::is_alphanumeric) {
        safe
    } else {
        "Project".into()
    }
}

// Build the folder using generated names only. Keep its XML self-contained,
// so deleting an extracted file does not destroy the editable document.
pub(super) fn unpack(p: &Project) -> Result<(), String> {
    if !valid_id(&p.id) {
        return Err("Invalid project id".into());
    }
    let dir = projects_dir();
    // A ZIP can be the first document opened on a fresh installation.
    if !check_dir(&dir)? {
        fs::create_dir_all(&dir).map_err(reason)?;
        if !check_dir(&dir)? {
            return Err("Cannot create the project library".into());
        }
    }
    let dest = dir.join(format!("{} - {}", folder_title(&p.title), p.id));
    if dest.exists() {
        return Err("Project folder already exists".into());
    }
    let tmp = dir.join(new_id(".import"));
    fs::create_dir(&tmp).map_err(reason)?;
    let result = (|| {
        let files = archive::package(p, true)?.files;
        for (name, bytes) in files {
            let path = tmp.join(name);
            json_store::atomic_write(&path, &bytes).map_err(reason)?;
        }
        save_project(&tmp.join("project.xml"), p)?;
        fs::rename(&tmp, &dest).map_err(reason)?;
        #[cfg(unix)]
        fs::File::open(&dir)
            .and_then(|d| d.sync_all())
            .map_err(reason)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Layer, LayerKind};
    use eframe::egui::Color32;
    use serde_json::json;

    fn draft() -> Project {
        create_project(&json!({"title":"Sketch","width":45,"height":1200,"fps":60,"draft":true,"auto_size":true,"background":[1,2,3,4]})).unwrap()
    }
    #[test]
    fn archive_discard_only_unedited_drafts_and_save_first_layer() {
        with_temporary_library(|| {
            let mut p = draft();
            let path = project_file_path(&p.id).unwrap();
            assert!(!path.exists());
            p.metadata.insert(LAYERS_KEY.into(), json!([]));
            store_project(&p).unwrap();
            assert_eq!(list_projects().unwrap()["projects"], json!([]));
            assert!(library::placeholder(&active_project().unwrap()));
            let mut p = draft();
            assert!(!path.exists());
            let real = project_file_path(&p.id).unwrap();
            let layer = Layer::new(
                "Text".into(),
                LayerKind::Text,
                "text",
                Color32::WHITE,
                0.,
                3.,
            );
            p.metadata.insert(LAYERS_KEY.into(), json!([layer]));
            let revision = live::document();
            assert!(save_session(&p, &revision).unwrap().is_some());
            assert!(real.is_file());
            assert_eq!(real.extension().unwrap(), "xml");
            assert_eq!(
                list_projects().unwrap()["projects"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            let stored = load_project(&real).unwrap();
            assert_eq!(stored.metadata[LAYERS_KEY], p.metadata[LAYERS_KEY]);
            assert_eq!(stored.metadata["exoalign.background"], json!([1, 2, 3, 4]));
            assert_eq!(stored.metadata["exoalign.auto_size"], true);
            assert!(!stored.metadata.contains_key(library::DRAFT));
            let _ = draft();
            let reopened = open_project_from_library(&p.id).unwrap();
            assert_eq!(reopened, stored);
            // Stale tab, no remaining layers. Existing work must not disappear.
            p.metadata.insert(LAYERS_KEY.into(), json!([]));
            assert_eq!(save_session(&p, &revision).unwrap(), None);
            assert_eq!(load_project(&real).unwrap(), stored);
            store_project(&p).unwrap();
            assert!(!library::placeholder(&active_project().unwrap()));
            assert_eq!(
                list_projects().unwrap()["projects"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        })
    }

    #[test]
    fn archive_promotes_groups_nulls_and_media_without_requiring_visual_tracks() {
        with_temporary_library(|| {
            for name in ["null", "group", "shape", "text", "drawing", "camera"] {
                let p = draft();
                call_tool("layer_add", &json!({"kind":name})).unwrap();
                let path = project_file_path(&p.id).unwrap();
                let doc = load_project(&path).unwrap();
                assert_eq!(doc.metadata[LAYERS_KEY][0]["kind"], name);
                assert!(!library::placeholder(&doc));
            }
            let mut p = draft();
            p.media = crate::archive::tests::example().media;
            store_project(&p).unwrap();
            assert!(project_file_path(&p.id).unwrap().is_file());
            let mut bad = draft();
            bad.metadata.insert(LAYERS_KEY.into(), json!("invalid"));
            assert!(!library::blank(&bad));
        })
    }

    #[test]
    fn archive_home_refresh_tracks_active_replacement_move_and_deletion() {
        with_temporary_library(|| {
            let dir = projects_dir();
            let mut project = crate::archive::tests::example();
            project.title = "Before".into();
            let path = document(&dir, &project.id).unwrap();
            save_project(&path, &project).unwrap();
            let rows = summaries(&dir, &project.id).unwrap();
            assert_eq!(rows[0]["title"], "Before");
            assert_eq!(rows[0]["active"], true);
            assert_eq!(summaries(&dir, "").unwrap()[0]["active"], false);
            let old = stamp(&path).unwrap();

            // Simulate a second editor replacing the XML on a disk with
            // coarse timestamps. The new title takes the same byte count.
            project.title = "Second".into();
            save_project(&path, &project).unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(old.modified)
                .unwrap();
            assert_eq!(stamp(&path).unwrap().bytes, old.bytes);
            assert_eq!(summaries(&dir, "").unwrap()[0]["title"], "Second");
            let trash = dir.join("Trash");
            fs::create_dir(&trash).unwrap();
            let moved = document(&trash, &project.id).unwrap();
            fs::rename(path, &moved).unwrap();
            assert!(summaries(&dir, "").unwrap().is_empty());
            assert_eq!(summaries(&trash, "").unwrap()[0]["title"], "Second");
            fs::remove_file(moved).unwrap();
            assert!(summaries(&trash, "").unwrap().is_empty());
        })
    }

    #[test]
    fn archive_zip_restores_in_own_folder_and_trash_moves_every_asset() {
        with_temporary_library(|| {
            let mut p = crate::archive::tests::example();
            let original = archive::zip(&p).unwrap();
            p = archive::read(&original).unwrap();
            p.metadata.insert(archive::UNPACK.into(), true.into());
            let new = import_project(p.clone()).unwrap();
            assert_ne!(new.id, p.id);
            let path = project_file_path(&new.id).unwrap();
            assert_eq!(path.file_name().unwrap(), "project.xml");
            assert_eq!(path.parent().unwrap().parent().unwrap(), projects_dir());
            assert_eq!(load_project(&path).unwrap(), new);
            let files = archive::package(&new, true).unwrap().files;
            for (name, b) in &files {
                assert_eq!(fs::read(path.parent().unwrap().join(name)).unwrap(), *b)
            }
            let second = import_project(p).unwrap();
            assert_ne!(path, project_file_path(&second.id).unwrap());
            let operate =
                |action| manage_projects(&json!({"action":action,"ids":[new.id]})).unwrap();
            operate("trash");
            assert!(!path.parent().unwrap().exists());
            let trash = library::trash_path(&new.id).unwrap();
            for (name, _) in &files {
                assert!(trash.parent().unwrap().join(name).is_file())
            }
            assert!(store_project(&new).is_err());
            operate("restore");
            assert_eq!(open_project_from_library(&new.id).unwrap(), new);
            assert!(path.parent().unwrap().join("fonts").is_dir());
            assert!(store_project(&new).is_ok());
        })
    }

    #[test]
    fn archive_non_destructive_legacy_copy_respects_trash() {
        with_temporary_library(|| {
            let old = projects_dir().with_file_name("legacy");
            let p = crate::archive::tests::example();
            let src = old.join("old-id.exoalign");
            save_project(&src, &p).unwrap();
            let before = fs::read(&src).unwrap();
            copy_from(&old, &projects_dir()).unwrap();
            let xml = project_file_path(&p.id).unwrap();
            assert_eq!(load_project(&xml).unwrap(), p);
            manage_projects(&json!({"action":"trash","ids":[p.id]})).unwrap();
            copy_from(&old, &projects_dir()).unwrap();
            assert!(!xml.exists());
            assert_eq!(fs::read(&src).unwrap(), before);
            assert_eq!(
                load_project(&library::trash_path(&p.id).unwrap()).unwrap(),
                p
            );
        })
    }

    #[test]
    fn archive_malformed_sibling_does_not_block_home_trash_or_migration() {
        with_temporary_library(|| {
            let root = projects_dir();
            let old = root.with_file_name("legacy");
            let original = crate::archive::tests::example();
            save_project(&old.join("old-id.exoalign"), &original).unwrap();
            let corrupt = old.join("corrupt.exoalign");
            fs::write(&corrupt, b"{unfinished").unwrap();
            fs::create_dir_all(root.join("Trash")).unwrap();
            fs::create_dir(root.join("Unfinished - sample")).unwrap();
            fs::write(
                root.join("Unfinished - sample/project.xml"),
                b"<unfinished>",
            )
            .unwrap();
            fs::write(root.join("Trash/invalid.xml"), b"wrong format").unwrap();
            fs::write(root.join("is-broken.xml"), b"<broken>").unwrap();
            let oversized = root.join("too-large.xml");
            fs::File::create(&oversized)
                .unwrap()
                .set_len(archive::MAX_XML as u64 + 1)
                .unwrap();
            assert!(load_project(&oversized).is_err());
            copy_from(&old, &root).unwrap();
            let list = list_projects().unwrap();
            assert_eq!(list["projects"].as_array().unwrap().len(), 1);
            assert_eq!(list["projects"][0]["id"], original.id);
            assert_eq!(open_project_from_library(&original.id).unwrap(), original);
            let trash = manage_projects(&json!({"action":"trash","ids":[original.id]})).unwrap();
            assert_eq!(trash["projects"], json!([]));
            assert_eq!(trash["trash"].as_array().unwrap().len(), 1);
            manage_projects(&json!({"action":"restore","ids":[original.id]})).unwrap();
            assert_eq!(fs::read(&corrupt).unwrap(), b"{unfinished");
            assert_eq!(fs::read(root.join("is-broken.xml")).unwrap(), b"<broken>");
            assert_eq!(
                fs::read(root.join("Trash/invalid.xml")).unwrap(),
                b"wrong format"
            );
            assert_eq!(
                load_project(&project_file_path(&original.id).unwrap()).unwrap(),
                original
            );
        })
    }

    #[test]
    fn archive_unreadable_selection_leaves_healthy_project_intact() {
        with_temporary_library(|| {
            let unsaved = draft();
            assert!(manage_projects(&json!({"action":"trash","ids":[unsaved.id]})).is_err());
            let original = import_project(crate::archive::tests::example()).unwrap();
            let path = project_file_path(&original.id).unwrap();
            let before = fs::read(&path).unwrap();
            let broken = projects_dir().join("broken.xml");
            fs::write(&broken, b"<broken>").unwrap();
            let result = manage_projects(&json!({"action":"trash","ids":[original.id,"broken"]}));
            assert!(result.is_err());
            assert_eq!(fs::read(&path).unwrap(), before);
            assert_eq!(fs::read(&broken).unwrap(), b"<broken>");
            assert_eq!(active_project().unwrap(), original);
            assert!(!library::trash_path(&original.id).unwrap().exists());
        })
    }
}
