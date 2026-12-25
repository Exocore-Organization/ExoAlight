//! Only completed UI renders enter this cache. Saved copies live separately in
//! Exports, so eviction cannot delete or modify a user's saved file.
use super::*;
use sha2::{Digest, Sha256};

pub(super) fn directory() -> Result<PathBuf, String> {
    checked_dir(".export-preview")
}

// Sample keyframed values at the same instant as frame zero before hashing.
// Otherwise moving only the playhead changes the serialized pose of a layer.
pub(super) fn prepare(project: Project, ext: &str) -> Result<(Project, String), String> {
    let mut state = crate::state::EditorState::new(project, None);
    state.seek(0.);
    state.sync_project()?;
    let mut p = state.project;
    for name in [
        PLAYHEAD_KEY,
        "exoalign.edit_ms",
        "exoalign.editor.markers",
        "exoalign.editor.layer_presets",
        library::DRAFT,
    ] {
        p.metadata.remove(name);
    }
    let mut hash = Sha256::new();
    hash.update(b"exoalign-render-v1");
    hash.update(ext);
    // Stream embedded video, fonts and image data. Never build a JSON buffer.
    serde_json::to_writer(&mut hash, &p).map_err(|e| e.to_string())?;
    Ok((p, format!("{:x}", hash.finalize())))
}

fn parse(path: &Path) -> Option<(&str, u64)> {
    if !matches!(path.extension()?.to_str()?, "mp4" | "gif") {
        return None;
    }
    let (key, size) = path.file_stem()?.to_str()?.split_once('-')?;
    if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((key, size.parse().ok()?))
}

pub(super) fn valid(path: &Path) -> bool {
    parse(path).is_some_and(|(_, size)| {
        size > 0
            && path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() == size)
    })
}

pub(super) fn find(dir: &Path, key: &str, ext: &str) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if parse(&path).is_some_and(|(k, _)| k == key) && path.extension().is_some_and(|e| e == ext)
        {
            if valid(&path) {
                return Some(path);
            }
            // A truncated cache entry would block atomic publication of its replacement.
            if path.symlink_metadata().is_ok_and(|m| m.is_file()) {
                let _ = fs::remove_file(&path);
            }
        }
    }
    None
}

// Retain up to three recent previews within 512 MiB, always keeping the
// just-completed render even if that one file exceeds the budget.
pub(super) fn prune(dir: &Path, current: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut older = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path == current || parse(&path).is_none() {
            continue;
        }
        if let Ok(meta) = path.symlink_metadata() {
            if meta.is_file() {
                older.push((meta.modified().unwrap_or(UNIX_EPOCH), meta.len(), path));
            }
        }
    }
    older.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let mut bytes = current.metadata().map_or(0, |m| m.len());
    for (i, (_, len, path)) in older.into_iter().enumerate() {
        bytes = bytes.saturating_add(len);
        if i >= 2 || bytes > 512 * 1024 * 1024 {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{EditorState, LayerKind};
    use eframe::egui::Color32;

    #[test]
    fn preview_key_tracks_render_inputs_and_ignores_transport() {
        let mut s = EditorState::new(
            Project::new(
                "cache-check",
                "Preview",
                480,
                320,
                FrameRate {
                    numerator: 30,
                    denominator: 1,
                },
            ),
            None,
        );
        s.add_layer(LayerKind::Shape, "Top", "Circle", Color32::LIGHT_GREEN);
        s.add_layer(LayerKind::Shape, "Other", "Rectangle", Color32::LIGHT_RED);
        s.sync_project().unwrap();
        let key = |p: &Project| prepare(p.clone(), "mp4").unwrap().1;
        let k = key(&s.project);
        s.seek_frame(4);
        s.add_marker();
        s.sync_project().unwrap();
        assert_eq!(k, key(&s.project));
        let reloaded = crate::archive::read(&crate::archive::xml(&s.project).unwrap()).unwrap();
        assert_eq!(k, key(&reloaded));
        assert_ne!(k, prepare(s.project.clone(), "gif").unwrap().1);
        let mut size = s.project.clone();
        size.height += 2;
        assert_ne!(k, key(&size));
        let mut rate = s.project.clone();
        rate.frame_rate.numerator = 60;
        assert_ne!(k, key(&rate));
        let mut font = s.project.clone();
        font.metadata
            .insert("exoalign.fonts".into(), json!({"typeface":"different"}));
        assert_ne!(k, key(&font));
        for edit in 0..4 {
            match edit {
                0 => s.layers.swap(0, 1),
                1 => s.layers[0].end_sec -= 0.1,
                2 => s.layers[1].opacity = 0.45,
                _ => s.layers[0].position[0] += 0.02,
            }
            let prev = key(&s.project);
            s.sync_project().unwrap();
            assert_ne!(key(&s.project), prev);
        }
    }

    #[test]
    fn preview_eviction_preserves_unrelated_files_and_rejects_short_writes() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let other = dir.join("mine.mp4");
        fs::write(&other, [1]).unwrap();
        let mut current = PathBuf::new();
        for n in 1..=6 {
            current = dir.join(format!("{n:064x}-2.mp4"));
            fs::write(&current, [2, 3]).unwrap();
            prune(dir, &current);
        }
        assert_eq!(fs::read_dir(dir).unwrap().count(), 4);
        assert!(other.is_file());
        assert!(valid(&current));
        fs::write(&current, [0]).unwrap();
        assert!(find(dir, &format!("{:064x}", 6), "mp4").is_none());
        assert!(!current.exists());
    }
}
