//! Bounded undo/redo snapshots for editor transactions.
use crate::project::Project;
use std::fmt;

#[derive(Debug)]
pub enum HistoryError {
    InvalidProject(crate::project::ProjectError),
    Serialization(serde_json::Error),
    SnapshotTooLarge,
}
impl fmt::Display for HistoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProject(e) => write!(f, "history snapshot project is invalid: {e:?}"),
            Self::Serialization(e) => write!(f, "cannot encode history snapshot: {e}"),
            Self::SnapshotTooLarge => {
                f.write_str("single history snapshot exceeds the configured memory limit")
            }
        }
    }
}
impl std::error::Error for HistoryError {}

#[derive(Clone, Debug)]
struct Snapshot {
    project: Project,
    bytes: usize,
}

#[derive(Clone, Debug)]
pub struct ProjectHistory {
    entries: Vec<Snapshot>,
    cursor: usize,
    max_entries: usize,
    max_bytes: usize,
    used_bytes: usize,
}

impl ProjectHistory {
    pub fn new(
        initial: Project,
        max_entries: usize,
        max_bytes: usize,
    ) -> Result<Self, HistoryError> {
        initial.validate().map_err(HistoryError::InvalidProject)?;
        let bytes = serde_json::to_vec(&initial)
            .map_err(HistoryError::Serialization)?
            .len();
        if max_entries == 0 || bytes > max_bytes {
            return Err(HistoryError::SnapshotTooLarge);
        }
        Ok(Self {
            entries: vec![Snapshot {
                project: initial,
                bytes,
            }],
            cursor: 0,
            max_entries,
            max_bytes,
            used_bytes: bytes,
        })
    }
    pub fn current(&self) -> &Project {
        &self.entries[self.cursor].project
    }
    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }
    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.entries.len()
    }
    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }
    pub fn record(&mut self, project: Project) -> Result<bool, HistoryError> {
        project.validate().map_err(HistoryError::InvalidProject)?;
        if &project == self.current() {
            return Ok(false);
        }
        let bytes = serde_json::to_vec(&project)
            .map_err(HistoryError::Serialization)?
            .len();
        if bytes > self.max_bytes {
            return Err(HistoryError::SnapshotTooLarge);
        }
        while self.entries.len() > self.cursor + 1 {
            let removed = self.entries.pop().unwrap();
            self.used_bytes -= removed.bytes;
        }
        self.entries.push(Snapshot { project, bytes });
        self.cursor = self.entries.len() - 1;
        self.used_bytes += bytes;
        while self.entries.len() > 1
            && (self.entries.len() > self.max_entries || self.used_bytes > self.max_bytes)
        {
            let removed = self.entries.remove(0);
            self.used_bytes -= removed.bytes;
            self.cursor = self.cursor.saturating_sub(1);
        }
        Ok(true)
    }
    pub fn undo(&mut self) -> Option<&Project> {
        if !self.can_undo() {
            return None;
        }
        self.cursor -= 1;
        Some(self.current())
    }
    pub fn redo(&mut self) -> Option<&Project> {
        if !self.can_redo() {
            return None;
        }
        self.cursor += 1;
        Some(self.current())
    }
    pub fn set_limits(&mut self, max_entries: usize, max_bytes: usize) -> Result<(), HistoryError> {
        if max_entries == 0 || max_bytes < self.entries[self.cursor].bytes {
            return Err(HistoryError::SnapshotTooLarge);
        }
        self.max_entries = max_entries;
        self.max_bytes = max_bytes;
        while self.entries.len() > 1
            && (self.entries.len() > max_entries || self.used_bytes > max_bytes)
        {
            let removed = self.entries.remove(0);
            self.used_bytes -= removed.bytes;
            self.cursor = self.cursor.saturating_sub(1);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::FrameRate;
    fn project(title: &str) -> Project {
        Project::new(
            "history",
            title,
            640,
            480,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        )
    }
    #[test]
    fn undo_redo_and_branching_are_consistent() {
        let mut history = ProjectHistory::new(project("A"), 10, 1_000_000).unwrap();
        history.record(project("B")).unwrap();
        history.record(project("C")).unwrap();
        assert_eq!(history.undo().unwrap().title, "B");
        assert_eq!(history.undo().unwrap().title, "A");
        assert!(history.redo().is_some());
        history.record(project("branch")).unwrap();
        assert!(!history.can_redo());
        assert_eq!(history.current().title, "branch");
    }
    #[test]
    fn history_obeys_entry_and_byte_limits() {
        let mut history = ProjectHistory::new(project("0"), 2, 1_000_000).unwrap();
        history.record(project("1")).unwrap();
        history.record(project("2")).unwrap();
        assert_eq!(history.current().title, "2");
        assert!(history.undo().is_some());
        assert_eq!(history.undo(), None);
        assert!(history.used_bytes() <= 1_000_000);
    }
}
