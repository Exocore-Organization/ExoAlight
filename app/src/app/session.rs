//! Android may destroy the Activity while MCP continues editing in another process.
//! Persist only a small view bookmark. The active document always wins.
use super::*;
use crate::server;
use std::{fs, io, io::Write, time::Duration};

#[cfg(target_os = "android")]
use std::sync::{mpsc, Arc, Mutex};

#[cfg(target_os = "android")]
static PAUSE: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);

// Called from the Android main thread, before NativeActivity suspends rendering.
// An acknowledgement is the sender dropping at the end of the frame. Never
// wait indefinitely on an unavailable surface, a slow disk or a project lock.
#[cfg(target_os = "android")]
pub(crate) fn flush_on_pause() {
    let (tx, rx) = mpsc::channel();
    let Ok(mut slot) = PAUSE.lock() else { return };
    *slot = Some(tx);
    drop(slot);
    let _ = std::thread::Builder::new()
        .name("pause-repaint".into())
        .spawn(server::repaint_window);
    let _ = rx.recv_timeout(Duration::from_millis(200));
}

#[cfg(target_os = "android")]
pub(super) fn pending_pause() -> Option<mpsc::Sender<()>> {
    PAUSE.lock().ok()?.take()
}

#[derive(Default)]
pub(super) struct Session {
    #[cfg(target_os = "android")]
    window: Option<Arc<egui::Context>>,
    saved: Option<Bookmark>,
    next: Option<Instant>,
}

#[derive(serde::Serialize, serde::Deserialize, PartialEq)]
struct Bookmark {
    page: ProjectPage,
    revision: String,
    sync: String,
    editor: Option<EditorView>,
}

#[derive(serde::Serialize, serde::Deserialize, PartialEq)]
struct EditorView {
    id: String,
    document: String,
    frame: i64,
    zoom: u16,
    grid: bool,
    group: Vec<String>,
    selected: Vec<String>,
    inspector_open: bool,
    tab: InspectorTab,
}

fn path() -> PathBuf {
    active_session_path().with_file_name("exoalight-view.json")
}

impl Bookmark {
    fn capture(app: &MotionApp) -> Self {
        Self {
            page: app.page,
            revision: app.remote.revision.clone(),
            sync: app.remote.sync.clone(),
            editor: app
                .editor
                .as_ref()
                .filter(|_| app.page == ProjectPage::Editor)
                .map(|e| EditorView {
                    id: e.project.id.clone(),
                    document: app.remote.document.clone(),
                    frame: e.frame(e.playhead_sec),
                    zoom: e.zoom_pct,
                    grid: e.show_grid,
                    group: e.group_path.iter().take(32).cloned().collect(),
                    selected: e.selected_ids.iter().take(128).cloned().collect(),
                    inspector_open: e.inspector_open,
                    tab: e.tab,
                }),
        }
    }

    fn read() -> io::Result<Self> {
        let file = fs::File::open(path())?;
        if file.metadata()?.len() > 65536 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(serde_json::from_reader(io::BufReader::new(file))?)
    }

    fn write(&self) -> io::Result<()> {
        let path = path();
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        tmp.write_all(&serde_json::to_vec(self)?)?;
        tmp.persist(path)?;
        Ok(())
    }
}

// Only the view and its current disk snapshot cross the worker boundary.
// Texture installation and all editor state changes stay on the UI thread.
pub(super) struct Resume {
    saved: Bookmark,
    project: Option<Result<(Project, String), String>>,
}

impl Resume {
    #[cfg(target_os = "android")]
    pub(super) fn has_project(&self) -> bool {
        matches!(&self.project, Some(Ok((p, _))) if !server::placeholder(p))
    }

    pub(super) fn read() -> Option<Self> {
        let saved = Bookmark::read().ok()?;
        let project = (saved.page == ProjectPage::Editor
            && saved.editor.is_some()
            && active_session_path().is_file())
        .then(|| server::snapshot(server::active_project));
        Some(Self { saved, project })
    }
}

impl MotionApp {
    pub(super) fn checkpoint(&mut self, force: bool) {
        let now = Instant::now();
        // Navigation changes are immediate. Keep regular seek/selection updates
        // out of drag and playback hot paths. Pause always records the last frame.
        if !force
            && self
                .session
                .saved
                .as_ref()
                .is_some_and(|s| s.page == self.page)
            && (self.session.next.is_some_and(|t| t > now)
                || self
                    .editor
                    .as_ref()
                    .is_some_and(|s| s.playing || s.timeline_drag_start.is_some()))
        {
            return;
        }
        self.session.next = Some(now + Duration::from_secs(1));
        let view = Bookmark::capture(self);
        if self.session.saved.as_ref() != Some(&view) {
            match view.write() {
                Ok(()) => self.session.saved = Some(view),
                Err(err) => self.status = format!("Could not remember the current view. {err}"),
            }
        }
    }

    #[cfg(test)]
    fn restore_session(&mut self, ctx: &egui::Context) {
        self.apply_session(ctx, Resume::read());
    }

    pub(super) fn apply_session(&mut self, ctx: &egui::Context, resume: Option<Resume>) {
        #[cfg(target_os = "android")]
        {
            let window = Arc::new(ctx.clone());
            server::watch_window(&window);
            self.session.window = Some(window);
        }
        let Some(Resume { saved, project }) = resume else {
            return;
        };
        // Don't replay an already applied transient MCP view or seek on reconnect.
        self.remote.revision = saved.revision;
        self.remote.sync = saved.sync;
        if saved.page != ProjectPage::Editor {
            self.page = saved.page;
            return;
        }
        self.page = ProjectPage::Projects;
        let Some(view) = saved.editor else { return };
        let Some(project) = project else { return };
        let snapshot = match project {
            Ok(snapshot) if server::placeholder(&snapshot.0) => return,
            Ok(snapshot) => snapshot,
            Err(e) => {
                self.status = format!("Could not resume the shared project. {e}");
                return;
            }
        };
        let same_project = snapshot.0.id == view.id;
        self.install_project(
            ctx,
            snapshot,
            Some(active_session_path()),
            "Resumed shared project",
        );
        if let Some(editor) = self.editor.as_mut().filter(|_| same_project) {
            if self.remote.document == view.document {
                editor.seek_frame(view.frame);
            }
            editor.zoom_pct = view.zoom.clamp(40, 300);
            editor.show_grid = view.grid;
            editor.set_group_path(view.group);
            if editor.select_siblings(view.selected).is_ok() {
                editor.tab = view.tab;
                editor.inspector_open = view.inspector_open;
                self.inspector_selection.clone_from(&editor.selected_layer);
                self.inspector_open = editor.inspector_open;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn create(ctx: &egui::Context, draft: bool) -> MotionApp {
        let p = server::snapshot(|| {
            server::create_project(&json!({
                "title":"Session", "width":640, "height":480, "fps":30, "draft":draft
            }))
        })
        .unwrap();
        let mut app = MotionApp::default();
        app.install_project(ctx, p, Some(active_session_path()), "");
        app
    }

    #[test]
    fn view_restores_without_reverting_background_edits() {
        server::with_temporary_library(|| {
            let ctx = egui::Context::default();
            let mut app = create(&ctx, true);
            let editor = app.editor.as_mut().unwrap();
            editor.create_empty_group();
            let id = editor.selected_layer.clone().unwrap();
            app.save_to_session(&ctx);
            let editor = app.editor.as_mut().unwrap();
            editor.seek_frame(27);
            editor.zoom_pct = 145;
            editor.tab = InspectorTab::Transform;
            app.remote.revision = "acknowledged".into();
            app.checkpoint(true);
            let mut restored = MotionApp::default();
            restored.restore_session(&ctx);
            let e = restored.editor.as_ref().unwrap();
            assert_eq!(e.frame(e.playhead_sec), 27);
            assert_eq!(e.zoom_pct, 145);
            assert_eq!(e.selected_layer.as_ref(), Some(&id));
            assert_eq!(e.tab, InspectorTab::Transform);
            assert_eq!(restored.remote.revision, "acknowledged");
            assert!(!e.dirty);

            let (mut newer, tag) = server::snapshot(server::active_project).unwrap();
            newer.title = "Changed via MCP".into();
            newer
                .metadata
                .insert(state::PLAYHEAD_METADATA_KEY.into(), 12.into());
            let latest_tag = server::save_session(&newer, &tag).unwrap().unwrap();
            let mut restored = MotionApp::default();
            restored.restore_session(&ctx);
            let e = restored.editor.as_ref().unwrap();
            assert_eq!(e.project.title, "Changed via MCP");
            assert_eq!(e.frame(e.playhead_sec), 12);
            assert_eq!(restored.remote.document, latest_tag);

            let switched = create(&ctx, false);
            let mut restored = MotionApp::default();
            restored.restore_session(&ctx);
            let e = restored.editor.as_ref().unwrap();
            assert_eq!(e.project.id, switched.editor.as_ref().unwrap().project.id);
            assert!(e.selected_layer.is_none());
            assert_eq!(e.frame(e.playhead_sec), 0);
        })
    }

    #[test]
    fn blanks_and_explicit_library_navigation_do_not_reopen_the_editor() {
        server::with_temporary_library(|| {
            let ctx = egui::Context::default();
            let mut app = create(&ctx, true);
            app.checkpoint(false);
            let mut restored = MotionApp::default();
            restored.restore_session(&ctx);
            assert_eq!(restored.page, ProjectPage::Projects);
            assert!(restored.editor.is_none());
            app.editor.as_mut().unwrap().create_empty_group();
            app.save_to_session(&ctx);
            app.page = ProjectPage::Templates;
            app.checkpoint(false);
            let mut restored = MotionApp::default();
            restored.restore_session(&ctx);
            assert_eq!(restored.page, ProjectPage::Templates);
            assert!(restored.editor.is_none());
            fs::write(path(), b"{").unwrap();
            let mut restored = MotionApp::default();
            restored.restore_session(&ctx);
            assert_eq!(restored.page, ProjectPage::Home);
            assert!(server::active_project().is_ok());
        })
    }
}
