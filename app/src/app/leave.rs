//! An editor may leave only once the latest local change is acknowledged.
//! Do not let a second project replace a pending or conflicted draft.
use super::*;
#[derive(Default)]
pub(super) struct Exit {
    pub to_library: bool,
    closing: bool,
    pub error: Option<String>,
}
impl MotionApp {
    pub(super) fn exit_pending(&self) -> bool {
        self.session_sync_enabled
            && (self.remote.saving()
                || self.remote.conflict
                || self.editor.as_ref().is_some_and(|s| s.dirty))
    }
    pub(super) fn navigate_after_save(&mut self, ctx: &egui::Context) {
        let unsaved = self.exit_pending();
        if ctx.input(|i| i.viewport().close_requested()) && (unsaved || self.output.busy()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.exit.closing = true;
        }
        let requesting = self.exit.to_library || self.exit.closing;
        if !requesting {
            return;
        }
        if self.remote.conflict {
            self.exit = Exit::default();
            return;
        }
        if let Some(s) = self.editor.as_mut() {
            s.playing = false;
        }
        if !unsaved {
            if self.exit.closing {
                if !self.output.busy() {
                    self.exit = Exit::default();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                return;
            }
            self.exit = Exit::default();
            self.page = ProjectPage::Projects;
            self.projects_loaded = false;
            self.videos.clear();
            self.sound.update(None);
            self.editor = None;
            self.session_sync_enabled = false;
            self.remote.document.clear();
            ctx.request_repaint();
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("finish-save")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 58.).clamp(148., 320.));
            if let Some(message) = self.exit.error.as_deref() {
                ui.heading("Project is still open");
                ui.label(message);
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Saving changes…");
                });
            }
            if ui.button("Stay in editor").clicked() {
                ui.close()
            }
        });
        if modal.should_close() {
            self.exit = Exit::default();
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(150));
    }
}
