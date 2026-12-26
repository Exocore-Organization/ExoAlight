use super::*;
use egui::{vec2, Ui};
use serde_json::{json, Value};
use std::collections::BTreeSet;

enum Prompt {
    Trash(Vec<String>),
    Permanent(String),
    Rename(String, String),
}
#[derive(Default)]
pub(super) struct Library {
    pub trash: Vec<Value>,
    pub selecting: bool,
    pub selected: BTreeSet<String>,
    pub busy: bool,
    incomplete: bool,
    prompt: Option<Prompt>,
    pub notice: String,
    pub search: bool,
}
impl Library {
    pub(super) fn has_prompt(&self) -> bool {
        self.prompt.is_some()
    }
    #[cfg(test)]
    pub(super) fn confirming_count(&self) -> Option<usize> {
        match &self.prompt {
            Some(Prompt::Trash(ids)) => Some(ids.len()),
            _ => None,
        }
    }
    pub fn cancel(&mut self) {
        self.selecting = false;
        self.selected.clear();
        self.prompt = None;
    }
    pub fn toggle(&mut self, id: String) {
        self.selecting = true;
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
    }
}

const LIBRARY_ERROR: &str = "The project list is incomplete. Reload before making changes.";

impl MotionApp {
    pub(super) fn apply_library(&mut self, result: Value) {
        if let Some(warning) = result["warning"].as_str() {
            self.status = warning.to_owned();
        }
        self.library.incomplete = !result["trash"].is_array();
        if self.page != ProjectPage::Editor {
            if let Some(token) = result["sync"].as_str() {
                self.remote.sync = token.to_owned();
            }
        }
        let mut result = result;
        if let Value::Array(projects) = result["projects"].take() {
            self.projects = projects
        }
        self.library.trash = match result["trash"].take() {
            Value::Array(rows) => rows,
            _ => Vec::new(),
        };
        if self.library.selecting {
            let rows = if self.library_section == LibrarySection::Trash {
                &self.library.trash
            } else {
                &self.projects
            };
            self.library
                .selected
                .retain(|id| rows.iter().any(|row| row["id"] == *id));
        }
        self.projects_loaded = true;
    }
    pub(super) fn action_result(&mut self, result: Result<Value, String>, op: &str) {
        self.library.busy = false;
        match result {
            Ok(list) if !list["projects"].is_array() || !list["trash"].is_array() => {
                self.library.incomplete = true;
            }
            Ok(list) => {
                self.apply_library(list);
                self.library.cancel();
                self.library.notice = match op {
                    "restore" => "Restored to your library",
                    "trash" => "Moved to Trash",
                    "delete_permanently" => "Project permanently deleted",
                    "duplicate" => "Copy saved",
                    _ => "Project renamed",
                }
                .into();
            }
            Err(e) => {
                self.library.notice = format!("Could not update projects. {e}");
            }
        }
    }
    fn manage(
        &mut self,
        _ctx: &egui::Context,
        op: &'static str,
        ids: Vec<String>,
        title: Option<String>,
    ) {
        if self.library.busy || self.library.incomplete || ids.is_empty() {
            return;
        }
        let mut args = json!({"action":op,"ids":ids});
        if op == "delete_permanently" {
            args["confirm_id"] = json!(ids[0]);
        }
        if let Some(name) = title {
            args["title"] = name.into()
        }
        self.library.busy = true;
        self.library.notice.clear();
        self.action_result(crate::server::manage_projects(&args), op);
    }
    pub(super) fn card_action(&mut self, ctx: &egui::Context, action: ProjectCardAction) {
        if self.library.incomplete && !matches!(action, ProjectCardAction::Open(_)) {
            self.page = ProjectPage::Projects;
            return;
        }
        match action {
            ProjectCardAction::Open(id) => self.open_library_project(ctx, &id),
            ProjectCardAction::Toggle(id) => {
                if self.page != ProjectPage::Projects {
                    self.page = ProjectPage::Projects;
                    self.library_section = LibrarySection::Projects;
                }
                self.library.toggle(id)
            }
            ProjectCardAction::Rename(id) => {
                let current = self
                    .projects
                    .iter()
                    .find(|p| p["id"] == id)
                    .and_then(|p| p["title"].as_str())
                    .unwrap_or("");
                self.library.prompt = Some(Prompt::Rename(id, current.to_owned()))
            }
            ProjectCardAction::Duplicate(id) => self.manage(ctx, "duplicate", vec![id], None),
            ProjectCardAction::Delete(id) => self.library.prompt = Some(Prompt::Trash(vec![id])),
        }
    }

    pub(super) fn confirm_library(&mut self, ctx: &egui::Context) {
        let Some(mut prompt) = self.library.prompt.take() else {
            return;
        };
        let mut cancel = false;
        let mut confirm = false;
        let modal = egui::Modal::new(egui::Id::unique("confirm-project-action"))
            .frame(
                egui::Frame::new()
                    .corner_radius(15)
                    .fill(theme::palette().panel)
                    .inner_margin(20),
            )
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 72.).clamp(155., 350.));
                ui.spacing_mut().item_spacing.y = 12.;
                let (action, enabled) = match &mut prompt {
                    Prompt::Trash(ids) => {
                        ui.heading(if ids.len() == 1 {
                            "Delete project?".into()
                        } else {
                            format!("Delete {} projects?", ids.len())
                        });
                        for p in self
                            .projects
                            .iter()
                            .filter(|p| ids.iter().any(|id| p["id"] == *id))
                            .take(3)
                        {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(p["title"].as_str().unwrap_or("Untitled"))
                                        .strong(),
                                )
                                .truncate(),
                            );
                        }
                        if ids.len() > 3 {
                            ui.label(format!("And {} more", ids.len() - 3));
                        }
                        ui.label("You can restore these projects from Trash.");
                        ("Move to Trash", true)
                    }
                    Prompt::Permanent(id) => {
                        ui.heading("Delete forever?");
                        let project = self.library.trash.iter().find(|p| p["id"] == id.as_str());
                        if let Some(row) = project {
                            ui.add(egui::Label::new(RichText::new(row["title"].as_str().unwrap_or("Untitled")).strong()).truncate());
                            ui.label("This permanently deletes the project and its bundled media and fonts. This cannot be undone.");
                        } else {
                            ui.label("This project is no longer in Trash.");
                        }
                        ("Delete forever", project.is_some())
                    }
                    Prompt::Rename(_, title) => {
                        ui.heading("Rename project");
                        ui.add(
                            egui::TextEdit::singleline(title)
                                .desired_width(ui.available_width())
                                .char_limit(160),
                        );
                        ("Save name", !title.trim().is_empty())
                    }
                };
                let p = theme::palette();
                ui.horizontal_wrapped(|ui| {
                    cancel = ui
                        .add_sized([72., 38.], egui::Button::new("Cancel"))
                        .clicked();
                    if ui.available_width() < 114. {
                        ui.end_row();
                    }
                    ui.add_enabled_ui(enabled, |ui| {
                        let fill = if matches!(action, "Move to Trash" | "Delete forever") {
                            Color32::from_rgb(184, 48, 70)
                        } else {
                            p.segmented_active_bg
                        };
                        confirm = ui
                            .add_sized(
                                [114., 38.],
                                egui::Button::new(RichText::new(action).color(Color32::WHITE))
                                    .fill(fill)
                                    .corner_radius(9),
                            )
                            .clicked();
                    });
                });
            });
        if cancel || modal.should_close() {
            return;
        }
        if !confirm {
            self.library.prompt = Some(prompt);
            return;
        }
        match prompt {
            Prompt::Permanent(id) => self.manage(ctx, "delete_permanently", vec![id], None),
            Prompt::Trash(ids) => self.manage(ctx, "trash", ids, None),
            Prompt::Rename(id, title) => self.manage(ctx, "rename", vec![id], Some(title)),
        }
    }
}

fn control(ui: &mut Ui, name: &str, color: Color32) -> bool {
    ui.add(
        egui::Button::new(
            RichText::new(name)
                .font(theme::font_semibold(12.))
                .color(color),
        )
        .min_size(vec2(0., 32.))
        .corner_radius(8)
        .fill(theme::palette().panel),
    )
    .clicked()
}

pub(super) fn projects(ui: &mut Ui, ctx: &egui::Context, app: &mut MotionApp) {
    let p = theme::palette();
    let mobile = is_home_mobile_layout(ctx.content_rect().width());
    ui.add_space(if mobile { 21. } else { 26. });
    let gap = if ui.available_width() < 280. { 5. } else { 10. };
    let w = ((ui.available_width() - gap * 2.) / 3.).min(133.);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (section, label) in [
            (LibrarySection::Projects, "Projects"),
            (LibrarySection::Elements, "Elements"),
            (LibrarySection::Trash, "Trash"),
        ] {
            let active = section == app.library_section;
            let fg = if active { Color32::WHITE } else { p.text_muted };
            let bg = if active {
                Color32::from_rgb(31, 34, 57)
            } else {
                p.panel
            };
            let b = egui::Button::new(
                RichText::new(label)
                    .font(theme::font_semibold(if w < 84. { 11. } else { 14. }))
                    .color(fg),
            )
            .fill(bg)
            .stroke(egui::Stroke::NONE)
            .corner_radius(12);
            if ui.add_sized([w, 40.], b).clicked() {
                app.library_section = section;
                app.library.cancel();
                app.library.notice.clear();
                app.search_text.clear();
            }
        }
    });
    if app.library_section == LibrarySection::Templates {
        app.library_section = LibrarySection::Projects;
        app.page = ProjectPage::Templates;
        return;
    }
    if app.library.incomplete {
        ui.add_space(10.);
        ui.label(RichText::new(LIBRARY_ERROR).color(p.danger));
        if control(ui, "Reload", p.text) {
            app.refresh_projects(ctx);
        }
    }
    let trash = app.library_section == LibrarySection::Trash;
    if trash && app.library.incomplete {
        return;
    }
    let elements = app.library_section == LibrarySection::Elements;
    if !trash
        && !elements
        && !app.library.selecting
        && !app.library.search
        && app.search_text.is_empty()
    {
        ui.add_space(14.);
        home::project_templates(ui, app);
    }
    ui.add_space(14.);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(if trash {
                "Trash"
            } else if elements {
                "Your elements"
            } else {
                "Your projects"
            })
            .font(theme::font_semibold(17.))
            .color(home::ink()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            egui::ComboBox::from_id_salt("library-sort")
                .width(132.)
                .height(168.)
                .selected_text(match app.project_sort {
                    ProjectSort::Date => "Sort by Date",
                    ProjectSort::Fps => "Sort by FPS",
                    ProjectSort::Name => "Sort by Name",
                })
                .show_ui(ui, |ui| {
                    ui.set_min_width(145.);
                    ui.spacing_mut().interact_size.y = 40.;
                    for (kind, label) in [
                        (ProjectSort::Date, "Sort by Date"),
                        (ProjectSort::Name, "Sort by Name"),
                        (ProjectSort::Fps, "Sort by FPS"),
                    ] {
                        let selected = app.project_sort == kind;
                        let text = if selected {
                            format!("✓  {label}")
                        } else {
                            format!("    {label}")
                        };
                        if ui
                            .add_sized(
                                [ui.available_width(), 40.],
                                egui::Button::selectable(selected, text),
                            )
                            .clicked()
                        {
                            app.project_sort = kind;
                            ui.close();
                        }
                    }
                });
        });
    });
    if mobile && (app.library.search || !app.search_text.is_empty()) {
        let width = ui.available_width();
        ui.allocate_ui(vec2(width, 42.), |ui| {
            draw_header_search(ui, &mut app.search_text, width)
        });
    }
    let visible = app.filtered_projects();
    let ids: BTreeSet<_> = visible
        .iter()
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect();
    app.library.selected.retain(|id| ids.contains(id));
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && app.library.prompt.is_none() {
        app.library.cancel()
    }
    let keys = !app.library.incomplete
        && app.library.prompt.is_none()
        && app.feed.info.is_none()
        && !app.feed.profile
        && !app.settings_open
        && !app.create_dialog
        && !ctx.egui_wants_keyboard_input();
    if keys && !ids.is_empty() && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A))
    {
        app.library.selecting = true;
        app.library.selected = ids.clone();
    }
    ui.add_space(6.);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        if app.library.selecting {
            let count = app.library.selected.len();
            ui.label(
                RichText::new(format!("{count} selected"))
                    .font(theme::font_medium(12.))
                    .color(home::ink()),
            );
            if control(
                ui,
                if count == ids.len() {
                    "Clear"
                } else {
                    "Select all"
                },
                p.accent,
            ) {
                if count == ids.len() {
                    app.library.selected.clear()
                } else {
                    app.library.selected = ids.clone()
                }
            }
            if control(ui, "Cancel", p.text) {
                app.library.cancel();
            } else if count > 0
                && !app.library.incomplete
                && (control(
                    ui,
                    if trash {
                        "Restore"
                    } else if count > 1 && count == ids.len() && app.search_text.trim().is_empty() {
                        "Delete all"
                    } else {
                        "Delete"
                    },
                    if trash { p.accent } else { p.danger },
                ) || (!trash && keys && ctx.input(|i| i.key_pressed(egui::Key::Delete))))
            {
                let selected = app.library.selected.iter().cloned().collect();
                if trash {
                    app.manage(ctx, "restore", selected, None)
                } else {
                    app.library.prompt = Some(Prompt::Trash(selected))
                }
            } else if trash
                && !app.library.incomplete
                && app.library.selected.len() == 1
                && control(ui, "Delete forever", p.danger)
            {
                if let Some(id) = app.library.selected.first() {
                    app.library.prompt = Some(Prompt::Permanent(id.clone()));
                }
            }
        } else {
            if !app.library.incomplete && !ids.is_empty() && control(ui, "Select", p.text) {
                app.library.selecting = true;
                app.library.notice.clear();
            }
            if mobile
                && control(
                    ui,
                    if app.library.search {
                        "Close search"
                    } else {
                        "Search"
                    },
                    p.text,
                )
            {
                app.library.search = !app.library.search;
                app.search_text.clear()
            }
            if !trash && !elements && control(ui, "Import ZIP", p.text) {
                app.open_project(ctx)
            }
            if !mobile && !trash && control(ui, "Open shared", p.text) {
                app.open_shared_project(ctx)
            }
        }
    });
    if app.library.busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Updating projects…");
        });
    }
    if !app.library.notice.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(&app.library.notice)
                    .size(13.)
                    .color(p.text_muted),
            );
            if app.library.notice == "Moved to Trash" && control(ui, "View Trash", p.accent) {
                app.library_section = LibrarySection::Trash;
                app.search_text.clear();
                app.library.notice.clear();
            }
            if ui.small_button("×").clicked() {
                app.library.notice.clear()
            }
        });
    }
    ui.add_space(9.);
    if visible.is_empty() {
        ui.add_space((ctx.content_rect().height() * 0.11).min(86.));
        ui.vertical_centered(|ui| {
            let searching = !app.search_text.is_empty();
            ui.label(
                RichText::new(if searching {
                    "No matches"
                } else if trash {
                    "Trash is empty"
                } else if elements {
                    "No elements… yet!"
                } else {
                    "No projects yet"
                })
                .font(theme::font_bold(21.))
                .color(home::ink()),
            );
            if searching {
                if ui.link("Clear search").clicked() {
                    app.search_text.clear()
                }
            } else if trash {
                ui.label("Deleted projects will appear here.");
            } else if ui
                .button(if elements {
                    "Create an element"
                } else {
                    "Create your first project"
                })
                .clicked()
            {
                app.create_dialog = true;
            }
        });
    } else {
        draw_project_grid(ui, ctx, app, false, None);
    }
}

// Keep the library response small. Use the top few vector shapes for a quick
// composition sketch without loading media or running the effects renderer.
#[derive(serde::Serialize, serde::Deserialize)]
struct Sketch {
    shape: String,
    color: [u8; 4],
    position: [f32; 2],
    scale: [f32; 2],
    rotation: f32,
}

pub(crate) fn cover(project: &Project) -> Value {
    let shapes: Vec<_> = project
        .metadata
        .get("exoalign.editor.layers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|l| {
            l["kind"] == "shape"
                && l["visible"] == true
                && l["shape"].as_str().is_some_and(|s| s.len() <= 48)
        })
        .take(10)
        .filter_map(|l| Sketch::deserialize(l).ok())
        .collect();
    use serde::Deserialize;
    json!(shapes)
}

pub(super) fn thumbnail(p: &egui::Painter, r: egui::Rect, project: &Value) {
    let id = project["id"].as_str().unwrap_or("");
    let index = id
        .bytes()
        .fold(0usize, |n, b| n.wrapping_mul(31).wrapping_add(b as usize));
    let palette = theme::palette();
    let colors = palette.template_circle_gradients[index % 6];
    p.rect_filled(r, 10, colors[0].lerp_to_gamma(colors[1], 0.6));
    let dimensions = vec2(
        project["width"].as_u64().unwrap_or(1).max(1) as f32,
        project["height"].as_u64().unwrap_or(1).max(1) as f32,
    );
    let size = dimensions * (r.width() / dimensions.x).min((r.height() - 14.) / dimensions.y);
    let canvas = egui::Rect::from_center_size(r.center() - vec2(0., 3.), size);
    let pen = p.with_clip_rect(canvas);
    pen.rect_filled(canvas, 0, Color32::from_rgb(24, 27, 48));
    let mut count = 0;
    if let Some(sketch) = project["cover"].as_array() {
        use serde::Deserialize;
        for v in sketch.iter().rev() {
            let Ok(s) = Sketch::deserialize(v) else {
                continue;
            };
            let [red, green, blue, alpha] = s.color;
            let color = Color32::from_rgba_unmultiplied(red, green, blue, alpha);
            let center = canvas.min
                + size * vec2(s.position[0].clamp(-8., 8.), s.position[1].clamp(-8., 8.));
            let extent = size * vec2(s.scale[0].abs().min(10.), s.scale[1].abs().min(10.));
            let rotation = egui::emath::Rot2::from_angle(s.rotation.to_radians());
            let mut points = viewport::shape_local_points(extent, &s.shape);
            for pt in &mut points {
                *pt = center + rotation * pt.to_vec2();
            }
            crate::shapes::paint(&pen, &points, color);
            count += 1;
        }
    }
    if count == 0 {
        let c = r.center() - vec2(0., 6.);
        let pen = p.with_clip_rect(r.shrink(5.));
        pen.rect_filled(r, 6, Color32::from_rgb(24, 27, 48));
        for i in 0..4 {
            let radial = Vec2::angled((index % 8) as f32 * 0.6 + i as f32 * 0.42);
            pen.circle_stroke(
                c + radial * 6.,
                9. + i as f32 * 1.7,
                egui::Stroke::new(
                    1.6,
                    colors[0].lerp_to_gamma(Color32::WHITE, i as f32 * 0.24),
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn home_trash_restore_and_permanent_delete_refresh_the_library() {
        crate::server::with_temporary_library(|| {
            let ctx = egui::Context::default();
            let mut app = MotionApp::default();
            crate::server::test_mcp("layer_add", json!({"kind":"text","text":"Sample"}));
            app.apply_library(crate::server::ui_projects().unwrap());
            let id = app.projects[0]["id"].as_str().unwrap().to_owned();
            app.manage(&ctx, "trash", vec![id.clone()], None);
            assert_eq!(app.library.trash[0]["id"], id);
            app.manage(&ctx, "restore", vec![id.clone()], None);
            assert_eq!(app.projects[0]["id"], id);
            assert!(app.library.trash.is_empty());
            app.manage(&ctx, "trash", vec![id.clone()], None);
            app.manage(&ctx, "delete_permanently", vec![id], None);
            assert!(app.library.trash.is_empty() && app.projects.is_empty());
            assert_eq!(app.library.notice, "Project permanently deleted");
        });
    }

    #[test]
    fn failed_or_incomplete_update_keeps_selection_and_projects() {
        let mut app = MotionApp::default();
        let projects = json!([{"id":"p"}]);
        app.apply_library(json!({"projects":projects}));
        assert!(app.library.incomplete);
        app.apply_library(json!({"projects":projects,"trash":[]}));
        assert!(!app.library.incomplete);
        app.library.toggle("p".into());
        app.action_result(Err("Write failed".into()), "trash");
        assert!(app.library.notice.contains("Write failed"));
        assert!(app.library.selected.contains("p"));
        app.action_result(Ok(json!({"ok":true})), "trash");
        assert!(app.library.incomplete);
        assert!(app.library.selected.contains("p"));
        assert_eq!(app.projects.len(), 1);
    }
}
