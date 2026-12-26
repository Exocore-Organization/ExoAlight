//! Recoverable library changes shared by the editor and MCP.
use super::*;

pub(super) const DRAFT: &str = "exoalign.library.draft";

pub(super) fn trash_path(id: &str) -> Result<PathBuf, String> {
    storage::document(&projects_dir().join("Trash"), id)
}

// A missing layer list or an explicitly empty list may be a blank document.
// Malformed data, orphaned resources, groups and non-media layers all count
// as work to recover. Never infer a draft merely from the absence of tracks.
pub(super) fn blank(p: &Project) -> bool {
    p.tracks.is_empty()
        && p.media.is_empty()
        && p.metadata
            .get(LAYERS_KEY)
            .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty))
}

pub(crate) fn placeholder(p: &Project) -> bool {
    blank(p)
        && (p.metadata.get(DRAFT).is_some_and(|v| v == true)
            || p.id.starts_with("empty-") && p.title == "Untitled Project" && p.metadata.is_empty())
}

pub(super) fn promote(p: &Project, saved: bool) -> Option<Project> {
    if p.metadata.get(DRAFT).is_some_and(|v| v == true) && (saved || !blank(p)) {
        let mut persisted = p.clone();
        persisted.metadata.remove(DRAFT);
        Some(persisted)
    } else {
        None
    }
}

pub(super) fn preserve_previous(draft: bool) -> Result<(), String> {
    if draft {
        let p = active_project()?;
        if p.title == "Untitled Project"
            && p.metadata.is_empty()
            && blank(&p)
            && !project_file_path(&p.id)?.is_file()
        {
            // An untouched session created by the first Home listing.
            return Ok(());
        }
    }
    ensure_active_project_in_library().map(|_| ())
}

pub(super) fn list_trash() -> Result<Vec<Value>, String> {
    storage::summaries(&projects_dir().join("Trash"), "")
}

// Moving a project changes both directory entries. Persist the moves before
// replacing the active session so that a power loss cannot discard its backup.
fn sync_moves() -> Result<(), String> {
    #[cfg(unix)]
    for dir in [projects_dir(), projects_dir().join("Trash")] {
        fs::File::open(dir)
            .and_then(|d| d.sync_all())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(crate) fn manage(a: &Value) -> Result<Value, String> {
    let op = a["action"].as_str().ok_or("missing action")?;
    let ids: Vec<String> = serde_json::from_value(a["ids"].clone()).map_err(|e| e.to_string())?;
    if ids.is_empty() || ids.iter().collect::<std::collections::HashSet<_>>().len() != ids.len() {
        return Err("Choose one or more distinct projects".into());
    }
    let active = active_project()?;
    if op == "delete_permanently" {
        let [id] = ids.as_slice() else {
            return Err("Permanently delete one trashed project at a time".into());
        };
        if a["confirm_id"].as_str() != Some(id.as_str()) {
            return Err("Confirm permanent deletion with the same project ID in confirm_id".into());
        }
        let path = trash_path(id)?;
        if active.id == *id || project_file_path(id)?.exists() || path == project_path() {
            return Err("Only projects already in Trash can be permanently deleted".into());
        }
        // Re-read under the session lock. The request never supplies a path.
        if load_project(&path)?.id != *id {
            return Err("Trashed project ID mismatch".into());
        }
        let trash = projects_dir().join("Trash");
        let parent = path.parent().ok_or("Invalid Trash entry")?;
        if parent == trash {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        } else if parent.parent() == Some(trash.as_path())
            && parent
                .file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(&format!(" - {id}")))
            && path.file_name().is_some_and(|n| n == "project.xml")
        {
            fs::remove_dir_all(parent).map_err(|e| e.to_string())?;
        } else {
            return Err("Invalid project folder in Trash".into());
        }
        live::changed(None, None, None);
        sync_moves()?;
        return list_projects();
    }
    let restoring = op == "restore";
    let mut moves = vec![];
    let mut single = None;
    for id in &ids {
        let file = project_file_path(id)?;
        let trash = trash_path(id)?;
        let (src, dest) = if restoring {
            (trash, file)
        } else {
            (file, trash)
        };
        let shared = !restoring && *id == active.id && !src.exists();
        let p = if shared {
            active.clone()
        } else {
            if !src.symlink_metadata().is_ok_and(|m| m.is_file()) {
                return Err("Project unavailable. Refresh the library.".into());
            }
            load_project(&src).map_err(|e| e.to_string())?
        };
        if placeholder(&p) {
            return Err("The new project has no saved layers yet.".into());
        }
        if p.id != *id || dest.exists() || src == project_path() || dest == project_path() {
            return Err("Conflicting project ID. No projects were moved.".into());
        }
        if ids.len() == 1 {
            single = Some(p)
        }
        // A ZIP import moves as one unit with its original media and fonts.
        let (src, dest) = if src.file_name().is_some_and(|s| s == "project.xml")
            && src
                .parent()
                .and_then(|p| p.file_name())
                .is_some_and(|s| s.to_string_lossy().ends_with(&format!(" - {id}")))
        {
            let folder = src.parent().unwrap();
            let destination = dest.parent().unwrap().join(folder.file_name().unwrap());
            (folder.to_owned(), destination)
        } else {
            let destination = dest.with_extension(src.extension().unwrap_or_default());
            (src, destination)
        };
        if dest.symlink_metadata().is_ok() {
            return Err("Destination already exists".into());
        }
        moves.push((src, dest, shared));
    }
    match op {
        "rename" | "duplicate" => {
            let mut p = single.ok_or("Choose a single project")?;
            if op == "rename" {
                p.title = a["title"]
                    .as_str()
                    .map(str::trim)
                    .filter(|t| !t.is_empty() && t.chars().count() <= 160)
                    .ok_or("Use a name of 1 to 160 characters")?
                    .to_owned();
            } else {
                p.id = new_id("project");
                p.title.push_str(" Copy");
            }
            if p.id == active.id {
                store_project(&p)?
            } else {
                save_project(&project_file_path(&p.id)?, &p).map_err(|e| e.to_string())?
            }
        }
        "trash" | "restore" => {
            let dir = projects_dir().join("Trash");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                return Err("Invalid trash directory".into());
            }
            // Validate the entire selection first. Include the initial shared-only
            // session in the same transaction as library projects.
            let mut moved = 0;
            let commit = (|| -> Result<(), String> {
                for (src, dest, shared) in &moves {
                    if *shared {
                        save_project(src, &active).map_err(|e| e.to_string())?;
                    }
                    fs::rename(src, dest).map_err(|e| e.to_string())?;
                    moved += 1;
                }
                sync_moves()?;
                if !restoring && ids.contains(&active.id) {
                    let mut blank = Project::new(
                        new_id("empty"),
                        "Untitled Project",
                        1920,
                        1080,
                        FrameRate {
                            numerator: 30,
                            denominator: 1,
                        },
                    );
                    blank.duration_frames = 480;
                    save_project(&project_path(), &blank).map_err(|e| e.to_string())?;
                }
                Ok(())
            })();
            if let Err(e) = commit {
                for (src, dest, _) in moves[..moved].iter().rev() {
                    fs::rename(dest, src).map_err(|r| {
                        format!("Move failed ({e}). Check Trash for remaining projects ({r}).")
                    })?;
                }
                if moved != 0 {
                    sync_moves()?;
                }
                return Err(e);
            }
        }
        _ => return Err("Unknown library action".into()),
    }
    live::changed(None, None, None);
    list_projects()
}
