//! UI side of the local MCP bridge. Projects still use the normal save/sync path.
use super::*;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Client {
    next: Option<Instant>,
    pub(super) revision: String,
    pub(super) sync: String,
    pub(super) document: String,
    pub(super) conflict: bool,
    pub(super) conflict_error: Option<String>,
    was_busy: bool,
    window: Option<std::sync::Arc<egui::Context>>,
    activity: Option<(Instant, String)>,
    opacity: f32,
    generation: u64,
    pub(super) reused_port: Option<u16>,
    worker: Option<Worker>,
    saving: Option<std::thread::JoinHandle<Result<Option<String>, String>>>,
}

impl Drop for Client {
    fn drop(&mut self) {
        if let Some(job) = self.saving.take() {
            let _ = job.join();
        }
    }
}

struct Worker {
    reports: std::sync::mpsc::SyncSender<Value>,
    replies: std::sync::mpsc::Receiver<Value>,
    pending: bool,
}

impl Worker {
    fn start(ctx: egui::Context, port: u16) -> Self {
        let (reports, incoming) = std::sync::mpsc::sync_channel(1);
        let (outgoing, replies) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            while let Ok(report) = incoming.recv() {
                let reply = poll_existing(port, report).unwrap_or(Value::Null);
                if outgoing.send(reply).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            reports,
            replies,
            pending: false,
        }
    }
}

impl Client {
    pub(super) fn saving(&self) -> bool {
        self.saving.is_some()
    }

    // At most one snapshot can be on disk's critical path. Edits made while
    // saving set dirty again and are included in the following snapshot.
    pub(super) fn begin_save(
        &mut self,
        ctx: &egui::Context,
        project: Project,
    ) -> Result<(), String> {
        let base = self.document.clone();
        let ctx = ctx.clone();
        self.saving = Some(
            std::thread::Builder::new()
                .name("exo-save".into())
                .spawn(move || {
                    let result = crate::server::save_session(&project, &base);
                    ctx.request_repaint();
                    result
                })
                .map_err(|e| e.to_string())?,
        );
        Ok(())
    }
    pub(super) fn finish_save(&mut self, wait: bool) -> Result<(), String> {
        if !wait && self.saving.as_ref().is_some_and(|j| !j.is_finished()) {
            return Ok(());
        }
        let Some(job) = self.saving.take() else {
            return Ok(());
        };
        match job.join().map_err(|_| "Project save worker stopped")?? {
            Some(document) => {
                self.document = document;
                self.next = None;
                Ok(())
            }
            None => {
                self.conflict = true;
                Err("Shared project changed".into())
            }
        }
    }

    pub(super) fn save(&mut self, project: &Project) -> Result<(), String> {
        self.finish_save(true)?;
        match crate::server::save_session(project, &self.document)? {
            Some(document) => {
                self.document = document;
                Ok(())
            }
            None => {
                self.conflict = true;
                Err("Shared project changed".into())
            }
        }
    }
}

impl MotionApp {
    fn view_busy(&self, ctx: &egui::Context) -> bool {
        self.remote.conflict
            || self.remote.saving()
            || self.composition.editing()
            || ctx.input(|i| i.pointer.any_down())
            || ctx.egui_wants_keyboard_input()
            || self.library.busy
            || self.library.has_prompt()
            || self.editor.as_ref().is_some_and(|s| {
                s.dirty
                    || s.timeline_drag_start.is_some()
                    || s.holding_track()
                    || s.media_browser.busy()
                    || s.font_picker.busy()
            })
    }

    pub(crate) fn poll_view(&mut self, ctx: &egui::Context) {
        let busy = self.view_busy(ctx);
        if self.remote.was_busy && !busy {
            self.remote.next = None;
        }
        self.remote.was_busy = busy;
        if let Some(worker) = &mut self.remote.worker {
            if worker.pending {
                match worker.replies.try_recv() {
                    Ok(reply) => {
                        worker.pending = false;
                        self.receive_view(ctx, reply);
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => return,
                    Err(_) => self.remote.worker = None,
                }
            }
        }
        let now = Instant::now();
        #[cfg(target_os = "android")]
        if !crate::android::background::connected() {
            ctx.request_repaint_after(Duration::from_millis(750));
            return;
        }
        if self.remote.reused_port.is_none() {
            self.remote.window.get_or_insert_with(|| {
                let window = std::sync::Arc::new(ctx.clone());
                crate::server::watch_window(&window);
                window
            });
            let generation = crate::server::live_generation();
            if generation != self.remote.generation {
                self.remote.generation = generation;
                self.remote.next = None;
            }
        }
        if let Some(next) = self.remote.next.filter(|next| *next > now) {
            ctx.request_repaint_after(next - now);
            return;
        }
        self.remote.next = Some(now + Duration::from_millis(750));
        // The view report is observational. A long search or a large multi-
        // selection must never prevent the next sync request from fitting.
        let mut report = json!({
            "revision":self.remote.revision, "page":self.page, "busy":busy,
            "search":self.search_text.chars().take(512).collect::<String>(),
            "sort":self.project_sort, "section":self.library_section, "theme":self.theme_mode,
            "settings_open":self.settings_open, "create_dialog":self.create_dialog,
            "low_quality_preview":self.low_quality_preview, "sidebar_open":self.sidebar_override
        });
        report["sync"] = json!(self.remote.sync);
        report["document"] = json!(self.remote.document);
        report["wait"] = json!(true);
        report["separate_project"] = json!(true);
        report["reduce_motion"] = json!(self.feed.reduced);
        report["lesson"] = json!(self.feed.lesson.map(|i| i + 1));
        report["selected_projects"] =
            json!(self.library.selected.iter().take(200).collect::<Vec<_>>());
        if let Some(s) = self
            .editor
            .as_ref()
            .filter(|_| self.page == ProjectPage::Editor)
        {
            report["editor"] = json!({
                "project_id":s.project.id,
                "layer_ids":s.selected_ids.iter().take(128).filter(|id|id.len()<=128).collect::<Vec<_>>(),
                "group_path":s.group_path.iter().take(32).filter(|id|id.len()<=128).collect::<Vec<_>>(),
                "tab":s.tab, "add_tab":s.add_tab, "inspector_open":s.inspector_open,
                "zoom_pct":s.zoom_pct, "show_grid":s.show_grid, "playing":s.playing, "looping":s.looping,
                "camera_view":s.camera_view, "stage_tools":s.stage_tools,
                "frame":(s.playhead_sec*s.fps()).round() as u64, "effect_id":s.expanded_effect,
                "effect_type":s.effect_detail, "category":s.effect_browser_category,
                "search":s.effect_search.chars().take(512).collect::<String>(),
                "favorites_only":s.effect_favorites_only
            });
        }
        if let Some(port) = self.remote.reused_port {
            let worker = self
                .remote
                .worker
                .get_or_insert_with(|| Worker::start(ctx.clone(), port));
            worker.pending = worker.reports.try_send(report).is_ok();
        } else {
            if let Ok(reply) = crate::server::poll_view(report) {
                self.receive_view(ctx, reply);
            }
            if let Some(next) = self.remote.next {
                ctx.request_repaint_after(next.saturating_duration_since(Instant::now()));
            }
        }
    }

    pub(super) fn receive_view(&mut self, ctx: &egui::Context, reply: Value) {
        // An idle long poll already waited. Older servers and transport errors
        // return immediately, so leave the 750 ms fallback deadline in place.
        if !reply.is_null() {
            self.remote.next = Some(
                Instant::now() + Duration::from_millis(if reply["wake"] == true { 0 } else { 90 }),
            );
        }
        self.apply_view(ctx, reply);
    }

    fn apply_patch(&mut self, reply: &mut Value) -> bool {
        let Some(s) = &mut self.editor else {
            return false;
        };
        let patch = &reply["patch"];
        if patch["id"] != s.project.id || patch["base"] != self.remote.document {
            return false;
        }
        if let Some(frame) = patch["frame"].as_u64() {
            s.project
                .metadata
                .insert(state::PLAYHEAD_METADATA_KEY.into(), frame.into());
            s.seek(frame as f32 / s.fps());
        } else if let Some(title) = patch["title"].as_str() {
            s.project.title = title.to_owned();
            self.project_name = title.to_owned();
        } else if !patch["layer"].is_object()
            || !s.apply_shared_layer(reply["patch"]["layer"].take())
        {
            return false;
        }
        self.remote.document = reply["document"].as_str().unwrap_or_default().to_owned();
        self.projects_loaded = false;
        true
    }

    pub(crate) fn apply_view(&mut self, ctx: &egui::Context, mut reply: Value) {
        if reply.is_null() || self.view_busy(ctx) {
            return;
        }
        if let Some(stamp) = reply["sync"]
            .as_str()
            .filter(|s| *s != self.remote.sync)
            .map(str::to_owned)
        {
            if let Some(label) = reply["activity"].as_str() {
                self.remote.activity = Some((Instant::now(), label.to_owned()));
            }
            if let (Some(frame), Some(s)) = (reply["seek"].as_u64(), self.editor.as_mut()) {
                if reply["summary"]["id"] == s.project.id {
                    // An explicit seek is meaningful even when it points at the
                    // same saved frame after the user scrubbed locally.
                    s.seek(frame as f32 / s.fps());
                }
            }
            if reply.get("view").is_none() {
                if self.page == ProjectPage::Editor && self.session_sync_enabled {
                    if (reply["document"] == self.remote.document
                        && !self.remote.document.is_empty())
                        || self.apply_patch(&mut reply)
                    {
                        // Our own save, a library-only edit, or a bounded patch.
                        self.remote.sync = stamp;
                    } else {
                        self.request_update(ctx, reply);
                    }
                } else {
                    let row = reply["summary"].take();
                    if let Some(index) = self
                        .projects
                        .iter()
                        .position(|v| v["id"] == row["id"] && row["id"].is_string())
                    {
                        self.projects[index] = row;
                    } else {
                        self.projects_loaded = false;
                    }
                    self.remote.sync = stamp;
                }
                ctx.request_repaint();
                return;
            }
        }
        let Some(rev) = reply["revision"].as_str().map(str::to_owned) else {
            return;
        };
        if rev == self.remote.revision {
            return;
        }
        let Ok(page) = serde_json::from_value::<ProjectPage>(reply["view"]["page"].clone()) else {
            return;
        };
        if page == ProjectPage::Editor {
            if reply["load"] == true {
                self.request_update(ctx, reply);
                return;
            }
            if let Some(project) = reply.get_mut("project") {
                let Ok(project) = serde_json::from_value::<Project>(project.take()) else {
                    return;
                };
                let tag = reply["document"].as_str().unwrap_or_default().to_owned();
                self.accept_update(ctx, (project, tag));
            } else if self
                .editor
                .as_ref()
                .is_none_or(|s| s.project.id != reply["project_id"])
                || reply["document"] != self.remote.document
            {
                return;
            }
            if self.editor.is_none() {
                return;
            }
        }
        if let Some(stamp) = reply["sync"].as_str() {
            self.remote.sync = stamp.to_owned();
        }
        let v = &reply["view"];
        macro_rules! set {
            ($target:expr,$key:literal) => {
                if let Some(value) = v
                    .get($key)
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                {
                    $target = value;
                }
            };
        }
        self.library.cancel();
        self.feed.lesson = None;
        self.feed.profile = false;
        self.feed.info = None;
        self.page = page;
        self.settings_open = false;
        self.create_dialog = false;
        self.remote.revision = rev;
        if page != ProjectPage::Editor {
            self.projects_loaded = false;
            set!(self.search_text, "search");
            set!(self.project_sort, "sort");
            set!(self.library_section, "section");
            set!(self.theme_mode, "theme");
            set!(self.settings_open, "settings_open");
            set!(self.create_dialog, "create_dialog");
            set!(self.sidebar_override, "sidebar_open");
            set!(self.low_quality_preview, "low_quality_preview");
            set!(self.feed.reduced, "reduce_motion");
            if !self.settings_open && !self.create_dialog {
                self.feed.lesson = v["lesson"]
                    .as_u64()
                    .and_then(|n| n.checked_sub(1))
                    .filter(|i| *i < home::LESSONS.len() as u64)
                    .map(|i| i as usize);
            }
        } else if let Some(s) = &mut self.editor {
            let ids = v["layer_id"]
                .as_str()
                .map(|id| vec![id.to_owned()])
                .or_else(|| serde_json::from_value(v["layer_ids"].clone()).ok());
            if let Some(ids) = ids {
                if let Err(e) = s.select_siblings(ids) {
                    self.status = e;
                    return;
                }
            }
            if let Some(key) = v["effect_type"].as_str() {
                s.effect_detail = Some(key.strip_prefix("absent.").unwrap_or(key).into());
                s.tab = InspectorTab::Browser;
            }
            if v.get("effect_id").is_some() {
                s.tab = InspectorTab::Effects
            }
            if v.get("add_tab").is_some() {
                s.tab = InspectorTab::Add
            }
            set!(s.tab, "tab");
            set!(s.add_tab, "add_tab");
            if ["tab", "effect_type", "effect_id", "add_tab"]
                .iter()
                .any(|k| v.get(*k).is_some())
            {
                s.inspector_open = true
            }
            set!(s.inspector_open, "inspector_open");
            set!(s.zoom_pct, "zoom_pct");
            set!(s.show_grid, "show_grid");
            set!(s.stage_tools, "stage_tools");
            set!(s.camera_view, "camera_view");
            set!(s.playing, "playing");
            set!(s.looping, "looping");
            set!(s.expanded_effect, "effect_id");
            set!(s.effect_browser_category, "category");
            set!(s.effect_search, "search");
            set!(s.effect_favorites_only, "favorites_only");
            self.inspector_selection.clone_from(&s.selected_layer);
            self.inspector_open = s.inspector_open;
        }
        ctx.request_repaint();
    }
}

// When another native window owns the MCP port, its UI requests live in a
// separate process. Never wait for its HTTP response on the paint thread.
fn poll_existing(port: u16, report: Value) -> std::io::Result<Value> {
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpStream};
    let timeout = Duration::from_secs(5);
    let mut stream = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let body = report.to_string();
    write!(stream,"POST /api/view HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len())?;
    let mut response = String::new();
    stream
        .take(65 * 1024 * 1024)
        .read_to_string(&mut response)?;
    Ok(response
        .split_once("\r\n\r\n")
        .filter(|(h, _)| h.starts_with("HTTP/1.1 200 "))
        .and_then(|(_, body)| serde_json::from_str(body).ok())
        .unwrap_or(Value::Null))
}

impl MotionApp {
    fn request_update(&mut self, ctx: &egui::Context, reply: Value) {
        self.finish_update(
            ctx,
            reply,
            crate::server::snapshot(crate::server::active_project),
        );
    }

    pub(super) fn finish_update(
        &mut self,
        ctx: &egui::Context,
        mut reply: Value,
        result: Result<(Project, String), String>,
    ) {
        if self.view_busy(ctx) {
            return;
        }
        match result {
            Ok(snapshot) => {
                if reply["project_id"]
                    .as_str()
                    .is_some_and(|id| id != snapshot.0.id)
                {
                    self.remote.next = None;
                    return;
                }
                if let Some(stamp) = reply["sync"].as_str() {
                    self.remote.sync = stamp.to_owned();
                }
                self.accept_update(ctx, snapshot);
                if reply.get("view").is_some() && self.editor.is_some() {
                    reply["load"] = false.into();
                    reply["document"] = json!(self.remote.document);
                    self.apply_view(ctx, reply);
                }
            }
            Err(e) => {
                self.status = format!("Could not refresh shared project: {e}");
                self.remote.next = Some(Instant::now() + Duration::from_secs(2));
            }
        }
    }

    fn accept_update(&mut self, ctx: &egui::Context, (project, document): (Project, String)) {
        if project.id.starts_with("empty-")
            && project.title == "Untitled Project"
            && project.metadata.is_empty()
            && project.tracks.is_empty()
            && project.media.is_empty()
        {
            self.remote.document.clear();
            self.page = ProjectPage::Projects;
            self.editor = None;
            self.projects_loaded = false;
            self.session_sync_enabled = false;
            return;
        }
        if let Some(s) = self.editor.as_mut().filter(|s| s.project.id == project.id) {
            self.remote.document = document;
            if s.project != project {
                self.project_name.clone_from(&project.title);
                let added_above = project
                    .metadata
                    .get("exoalign.editor.layers")
                    .and_then(Value::as_array)
                    .is_some_and(|layers| {
                        layers.len() > s.layers.len()
                            && layers
                                .first()
                                .is_some_and(|top| s.layers.iter().all(|l| top["id"] != l.id))
                    });
                s.apply_shared(project);
                if added_above && s.selected_layer.is_none() && s.group_path.is_empty() {
                    ctx.data_mut(|data| {
                        data.insert_temp(egui::Id::unique("remote-reveal-top"), true)
                    });
                }
                load_image_previews(ctx, s, self.low_quality_preview);
                self.inspector_selection.clone_from(&s.selected_layer);
                self.inspector_open = s.inspector_open;
                self.projects_loaded = false;
            }
        } else {
            self.install_project(ctx, (project, document), None, "Opened shared project");
        }
    }

    pub(super) fn resolve_snapshot(&mut self, ctx: &egui::Context, snapshot: (Project, String)) {
        self.remote.conflict = false;
        self.remote.conflict_error = None;
        self.remote.sync.clear();
        // Both choices replace the draft. Do not retain unsaved sampled layers
        // just because the incoming JSON happens to equal a previous save.
        self.editor = None;
        self.accept_update(ctx, snapshot);
        self.remote.next = None;
    }

    fn resolve_conflict(&mut self, ctx: &egui::Context, copy: bool) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let local = if copy {
            // Include any edits made since the conflict was detected.
            if let Err(error) = editor.sync_project() {
                self.remote.conflict_error = Some(error);
                return;
            }
            let mut p = editor.project.clone();
            p.title = format!("{} (local copy)", p.title);
            Some(p)
        } else {
            None
        };
        match crate::server::snapshot(|| match local {
            Some(p) => crate::server::import_project(p),
            None => crate::server::active_project(),
        }) {
            Ok(p) => self.resolve_snapshot(ctx, p),
            Err(e) => self.remote.conflict_error = Some(e),
        }
    }

    pub(super) fn conflict_dialog(&mut self, ctx: &egui::Context) {
        if !self.remote.conflict {
            return;
        }
        let mut choice = None;
        let p = theme::palette();
        egui::Modal::new(egui::Id::unique("shared-edit-conflict"))
            .frame(egui::Frame::new().corner_radius(16).fill(p.panel).inner_margin(18))
            .show(ctx,|ui|{
                let w=(ctx.content_rect().width()-64.).clamp(160.,340.);
                ui.set_width(w);
                ui.spacing_mut().item_spacing.y = 10.;
                ui.label(RichText::new("Shared project changed").font(theme::font_semibold(17.)).color(p.text));
                ui.label("Keep your edits in a separate project, or discard them to load the latest shared version.");
                if let Some(err) = &self.remote.conflict_error {ui.colored_label(p.danger,err);}
                let button = |text:&str,fill,color|egui::Button::new(RichText::new(text).color(color).font(theme::font_semibold(13.)))
                    .fill(fill).corner_radius(10.).stroke(egui::Stroke::NONE);
                if ui.add_sized([w,40.],button("Open my edits as a copy",p.mint,p.ink)).clicked() {choice=Some(true)}
                if ui.add_sized([w,40.],button("Discard and reload",p.surface,p.danger)).clicked() {choice=Some(false)}
            });
        if let Some(copy) = choice {
            self.resolve_conflict(ctx, copy)
        }
    }
}

impl Client {
    pub(super) fn active(&self) -> bool {
        self.activity.is_some() && !self.conflict
    }

    pub(super) fn tick(&mut self, ctx: &egui::Context, reduced: bool) {
        let Some((since, _)) = &self.activity else {
            return;
        };
        let elapsed = since.elapsed().as_secs_f32();
        if elapsed >= 1.8 {
            self.activity = None;
            return;
        }
        self.opacity = if reduced {
            1.
        } else {
            ((1.8 - elapsed) * 4.).min(1.)
        };
        let remaining = if reduced {
            1.8 - elapsed
        } else {
            (1.55 - elapsed).max(0.033)
        };
        ctx.request_repaint_after(Duration::from_secs_f32(remaining));
    }

    // Draw only inside space allocated by the header. No extra interaction
    // region covers the canvas, project tabs or navigation.
    pub(super) fn badge(&self, ui: &egui::Ui, area: egui::Rect, compact: bool) {
        let Some((_, action)) = &self.activity else {
            return;
        };
        if !self.active() || area.width() < 40. {
            return;
        }
        let p = ui.painter_at(area);
        let palette = theme::palette();
        let color = if compact {
            palette.accent
        } else {
            Color32::WHITE
        };
        let font = if compact { 10.5 } else { 12. };
        let pad = if compact { 14. } else { 34. };
        let text = format!("MCP  ·  {action}");
        let mut galley = p.layout_no_wrap(text, theme::font_semibold(font), color);
        if compact && galley.size().x + pad > area.width() {
            galley = p.layout_no_wrap(galley.text().into(), theme::font_semibold(9.), color);
        }
        if galley.size().x + pad > area.width() {
            galley = p.layout_no_wrap("MCP".into(), theme::font_semibold(font), color);
        }
        let w = galley.size().x + pad;
        let rect = egui::Rect::from_center_size(
            area.center(),
            egui::vec2(w, if compact { 15. } else { 27. }),
        );
        if !compact {
            p.rect_filled(
                rect,
                14,
                Color32::from_rgb(28, 34, 54).gamma_multiply(self.opacity),
            );
        }
        let left = rect.left_center() + Vec2::X * if compact { 4. } else { 12. };
        p.circle_filled(
            left,
            if compact { 2.8 } else { 3.5 },
            (if compact {
                palette.accent
            } else {
                palette.mint
            })
            .gamma_multiply(self.opacity),
        );
        let offset = egui::vec2(if compact { 7. } else { 10. }, -galley.size().y / 2.);
        p.galley_with_override_text_color(
            left + offset,
            galley,
            color.gamma_multiply(self.opacity),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{test_mcp, with_temporary_library};

    fn call(name: &str, args: Value) -> Value {
        let mut reply = test_mcp(name, args);
        assert_eq!(
            reply["isError"], false,
            "{name}: {}",
            reply["content"][0]["text"]
        );
        reply["structuredContent"].take()
    }

    fn frame(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest()),
        )
    }

    #[test]
    fn live_mcp_updates_home_and_editor_without_losing_focus() {
        with_temporary_library(|| {
            let id = call(
                "project_create",
                json!({"title":"Shared","width":960,"height":540,"fps":30}),
            )["id"]
                .clone();
            let layer = call("layer_add", json!({"kind":"shape","shape":"Rectangle"}))["layer"]
                ["id"]
                .clone();
            call(
                "editor_view",
                json!({"layer_id":layer,"tab":"effects","show_grid":true,"zoom_pct":145}),
            );
            let mut home = MotionApp::default();
            let mut app = MotionApp::default();
            let ctx = egui::Context::default();
            let other = egui::Context::default();
            app.poll_view(&ctx);
            home.poll_view(&other);
            home.page = ProjectPage::Home;
            home.refresh_projects(&other);
            home.search_text = "abc".repeat(25_000);
            let state = app.editor.as_mut().unwrap();
            state.seek(1.5);
            assert_eq!(state.selected_layer.as_deref(), layer.as_str());
            for n in 0..8 {
                call(
                    "layer_update",
                    json!({"layer_id":layer,"properties":{"position":[0.4,0.6],"name":format!("Pass {n}")}}),
                );
            }
            app.poll_view(&ctx);
            let current = app.editor.as_ref().unwrap();
            assert_eq!(current.project, crate::server::active_project().unwrap());
            assert_eq!(current.selected().unwrap().name, "Pass 7");
            assert_eq!(current.playhead_sec, 1.5);
            call("project_set_title", json!({"title":"New title"}));
            call(
                "layer_effect_add",
                json!({"layer_id":layer,"effect_type":"flip"}),
            );
            home.poll_view(&other);
            app.poll_view(&ctx);
            assert_eq!(app.project_name, "New title");
            let s = app.editor.as_ref().unwrap();
            assert_eq!(s.selected().unwrap().name, "Pass 7");
            assert_eq!(s.selected().unwrap().effects.len(), 1);
            assert!(s.show_grid && s.inspector_open);
            assert_eq!(s.zoom_pct, 145);
            assert_eq!(s.tab, InspectorTab::Effects);
            assert_eq!(s.playhead_sec, 1.5);
            assert!(s.undo_stack.is_empty() && !s.dirty);
            assert_eq!(home.page, ProjectPage::Home);
            assert!(home.projects_loaded);
            assert_eq!(home.search_text.len(), 75000);
            let row = home.projects.iter().find(|p| p["id"] == id).unwrap();
            assert_eq!(row["title"], "New title");
            assert_eq!(row["cover"][0]["position"][0].as_f64().unwrap() as f32, 0.4);
            assert_eq!(home.remote.sync, app.remote.sync);
            assert_eq!(home.remote.activity.as_ref().unwrap().1, "Effect updated");
            call("timeline_set_playhead", json!({"frame":0}));
            app.poll_view(&ctx);
            assert_eq!(app.editor.as_ref().unwrap().playhead_sec, 0.);
            app.editor.as_mut().unwrap().seek(1.25);
            call("timeline_set_playhead", json!({"frame":0}));
            call("project_set_title", json!({"title":"After seek"}));
            app.poll_view(&ctx);
            assert_eq!(app.editor.as_ref().unwrap().playhead_sec, 0.);
            assert_eq!(app.project_name, "After seek");
            call("timeline_set_playhead", json!({"frame":60}));
            app.poll_view(&ctx);
            assert_eq!(app.editor.as_ref().unwrap().playhead_sec, 2.);
            call("layer_delete", json!({"layer_id":layer}));
            app.poll_view(&ctx);
            let s = app.editor.as_ref().unwrap();
            assert!(s.selected().is_none() && s.layers.is_empty());
            call("project_manage", json!({"action":"trash","ids":[id]}));
            app.poll_view(&ctx);
            assert_eq!(app.page, ProjectPage::Projects);
            assert!(app.editor.is_none() && !app.session_sync_enabled);
            home.poll_view(&other);
            assert!(!home.projects_loaded);
            home.refresh_projects(&other);
            assert!(home.library.trash.iter().any(|p| p["id"] == id));
            call("project_manage", json!({"action":"restore","ids":[id]}));
            home.poll_view(&other);
            assert!(!home.projects_loaded);
            home.refresh_projects(&other);
            assert!(home.projects.iter().any(|p| p["id"] == id));
        })
    }

    #[test]
    fn live_conflict_preserves_local_work_until_the_user_decides() {
        with_temporary_library(|| {
            let original = call(
                "project_create",
                json!({"title":"Local","width":120,"height":120,"fps":30}),
            )["id"]
                .clone();
            let ctx = egui::Context::default();
            let mut app = MotionApp::default();
            app.poll_view(&ctx);
            app.project_name = "Local draft".into();
            app.editor.as_mut().unwrap().dirty = true;
            call("project_set_title", json!({"title":"AI edit"}));
            app.poll_view(&ctx);
            assert_eq!(app.project_name, "Local draft");
            app.save_to_session(&ctx);
            assert!(app.remote.conflict);
            assert_eq!(crate::server::active_project().unwrap().title, "AI edit");
            // Simulate a local change made after the rejected upload was serialized.
            app.editor.as_mut().unwrap().add_layer(
                state::LayerKind::Shape,
                "Late",
                "Circle",
                Color32::RED,
            );
            app.resolve_conflict(&ctx, true);
            assert!(!app.remote.conflict);
            assert_eq!(app.project_name, "Local draft (local copy)");
            assert_eq!(app.editor.as_ref().unwrap().layers.len(), 1);
            assert_eq!(
                EditorState::new(crate::server::active_project().unwrap(), None)
                    .layers
                    .len(),
                1
            );
            let list = crate::server::list_projects().unwrap();
            assert!(list["projects"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["id"] == original && p["title"] == "AI edit"));
            app.project_name = "Another draft".into();
            app.editor.as_mut().unwrap().dirty = true;
            call("project_set_title", json!({"title":"New AI edit"}));
            app.save_to_session(&ctx);
            assert!(app.remote.conflict);
            app.editor.as_mut().unwrap().add_layer(
                state::LayerKind::Shape,
                "Discard",
                "Circle",
                Color32::RED,
            );
            app.resolve_conflict(&ctx, false);
            assert_eq!(app.editor.as_ref().unwrap().layers.len(), 1);
            assert_eq!(app.project_name, "New AI edit");
            assert!(!app.remote.conflict && !app.editor.as_ref().unwrap().dirty);
        })
    }

    #[test]
    fn live_indicator_and_pointer_deferral_on_phone_tablet_desktop() {
        with_temporary_library(|| {
            for (w, h) in [(258., 574.), (360., 716.), (768., 1024.), (1280., 800.)] {
                let size = Vec2::new(w, h);
                let ctx = egui::Context::default();
                theme::apply(&ctx);
                let mut app = MotionApp::default();
                call(
                    "project_create",
                    json!({"title":"Before","width":960,"height":540,"fps":30}),
                );
                frame(&ctx, &mut app, size, vec![]).drop_without_applying_deltas();
                let button = |pressed| egui::Event::PointerButton {
                    pos: egui::pos2(-5., -5.),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                call("project_set_title", json!({"title":"After"}));
                frame(&ctx, &mut app, size, vec![button(true)]).drop_without_applying_deltas();
                assert_eq!(app.project_name, "Before");
                frame(&ctx, &mut app, size, vec![button(false)]).drop_without_applying_deltas();
                assert_eq!(app.project_name, "After");
                for page in [
                    ProjectPage::Editor,
                    ProjectPage::Projects,
                    ProjectPage::Home,
                ] {
                    app.page = page;
                    call("layer_add", json!({"kind":"shape","shape":"Rectangle"}));
                    let output = frame(&ctx, &mut app, size, vec![]);
                    let label = output
                        .shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::Shape::Text(t)
                                if t.galley.text().contains("MCP  ·  Layer added") =>
                            {
                                Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(label.len(), 1, "{page:?} {w}");
                    assert!(
                        egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(label[0])
                    );
                    let header = if page == ProjectPage::Editor {
                        42.
                    } else {
                        64.
                    };
                    assert!(label[0].bottom() <= header, "{page:?} {w}: {:?}", label[0]);
                    output.drop_without_applying_deltas();
                }
                app.remote.activity.as_mut().unwrap().0 = Instant::now() - Duration::from_secs(3);
                frame(&ctx, &mut app, size, vec![]).drop_without_applying_deltas();
                assert!(app.remote.activity.is_none());
            }
        });
    }
}
