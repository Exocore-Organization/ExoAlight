//! Bounded project JSON persistence with same-directory atomic replacement.
use crate::project::Project;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_PROJECT_BYTES: u64 = 64 * 1024 * 1024;
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum StorageError {
    Io(io::Error),
    Json(serde_json::Error),
    InvalidProject(crate::project::ProjectError),
    TooLarge,
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "project file I/O failed: {e}"),
            Self::Json(e) => write!(f, "project JSON is invalid: {e}"),
            Self::InvalidProject(e) => write!(f, "project validation failed: {e:?}"),
            Self::TooLarge => f.write_str("project exceeds the 64 MiB safety limit"),
        }
    }
}
impl std::error::Error for StorageError {}
impl From<io::Error> for StorageError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}
impl From<serde_json::Error> for StorageError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

pub fn save_project(path: &Path, project: &Project) -> Result<(), StorageError> {
    project.validate().map_err(StorageError::InvalidProject)?;
    let bytes = serde_json::to_vec_pretty(project)?;
    if bytes.len() as u64 > MAX_PROJECT_BYTES {
        return Err(StorageError::TooLarge);
    }
    atomic_write(path, &bytes)
}

/// Commit a complete document with a same-directory rename. The caller
/// supplies the format-specific validation and size limit.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let file_name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "project path has no filename")
    })?;
    let mut temp_path;
    let mut file: File;
    loop {
        let sequence = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let mut name = file_name.to_os_string();
        name.push(format!(".{}.{}.tmp", std::process::id(), sequence));
        temp_path = parent.join(name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(opened) => {
                file = opened;
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(StorageError::Io(error)),
        }
    }
    let result = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp_path, path)?;
        // On Linux, syncing the containing directory makes the rename durable.
        #[cfg(unix)]
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result.map_err(StorageError::Io)
}

pub fn load_project(path: &Path) -> Result<Project, StorageError> {
    let metadata = fs::metadata(path)?;
    if metadata.len() > MAX_PROJECT_BYTES {
        return Err(StorageError::TooLarge);
    }
    let file = File::open(path)?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_PROJECT_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PROJECT_BYTES {
        return Err(StorageError::TooLarge);
    }
    let project: Project = serde_json::from_slice(&bytes)?;
    project.validate().map_err(StorageError::InvalidProject)?;
    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{FrameRate, Project};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn project_round_trips_through_atomic_file() {
        let root = std::env::temp_dir().join(format!(
            "exoalign-storage-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("project.json");
        let project = Project::new(
            "storage-test",
            "Storage",
            640,
            480,
            FrameRate {
                numerator: 24,
                denominator: 1,
            },
        );
        save_project(&path, &project).unwrap();
        assert_eq!(load_project(&path).unwrap(), project);
        fs::remove_dir_all(root).unwrap();
    }
}
