//! Non-blocking export and My Elements actions. Preserve the open project.
use super::*;
use crate::export::Format;
use crate::server::exports;
use serde_json::Value;
use std::time::Duration;
mod review;

fn clock(seconds: u64) -> String {
    let minutes = seconds / 60;
    let seconds = seconds % 60;
    if minutes >= 60 {
        format!("{}:{:02}:{seconds:02}", minutes / 60, minutes % 60)
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[derive(Default)]
pub(super) struct Queue {
    spec: Option<review::Spec>,
    review: Option<review::Review>,
    started: Option<Instant>,
    canceling: bool,
    checked: bool,
    id: Option<String>,
    next: Option<Instant>,
    latest: Option<Result<Value, String>>,
}

impl Queue {
    pub(super) fn busy(&self) -> bool {
        self.id.is_some() || self.review.as_ref().is_some_and(review::Review::busy)
    }

    pub(super) fn reviewing(&self) -> bool {
        self.review.is_some()
    }

    fn show_progress(&mut self, ctx: &egui::Context) {
        use egui::{Align2, Rect, Sense};
        let Some(id) = self.id.as_deref() else { return };
        let percent = self
            .latest
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .and_then(|v| v["progress"].as_u64())
            .unwrap_or(0);
        let elapsed = self.started.map_or(0., |t| t.elapsed().as_secs_f64());
        let eta = if percent == 0 {
            "Estimating…".to_owned()
        } else if percent >= 99 {
            "Finishing…".into()
        } else {
            format!(
                "{} left",
                clock((elapsed * (100 - percent) as f64 / percent as f64).ceil() as u64)
            )
        };
        let title = match &self.spec {
            None => "Exporting Project ZIP",
            Some(s) if s.gif => "Exporting GIF",
            Some(_) => "Exporting Video",
        };
        let screen = ctx.content_rect();
        let key = egui::Id::unique("render-in-progress");
        let mint = Color32::from_rgb(0, 245, 180);
        let white = Color32::WHITE;
        egui::Modal::new(key)
            .area(egui::Modal::default_area(key).default_size(screen.size()))
            .backdrop_color(Color32::from_black_alpha(208))
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
                let center = rect.center();
                let width = (rect.width() * 0.68)
                    .clamp(172., 410.)
                    .min(rect.width() - 20.);
                let painter = ui.painter();
                let bar = Rect::from_center_size(center, Vec2::new(width, 7.));
                painter.text(
                    center - Vec2::Y * 31.,
                    Align2::CENTER_CENTER,
                    title,
                    theme::font_semibold(18.),
                    white,
                );
                painter.rect_filled(bar, 4., Color32::from_rgb(35, 39, 57));
                if percent > 0 {
                    painter.rect_filled(
                        Rect::from_min_size(bar.min, Vec2::new(width * percent as f32 / 100., 7.)),
                        4.,
                        mint,
                    );
                }
                let text_y = Vec2::Y * 19.;
                painter.text(
                    bar.left_center() + text_y,
                    Align2::LEFT_CENTER,
                    format!("{percent}%"),
                    theme::font_semibold(13.),
                    white,
                );
                painter.text(
                    bar.right_center() + text_y,
                    Align2::RIGHT_CENTER,
                    eta,
                    theme::font_semibold(13.),
                    white,
                );
                painter.text(
                    center + Vec2::Y * 42.,
                    Align2::CENTER_CENTER,
                    format!("Elapsed  {}", clock(elapsed as u64)),
                    theme::font_semibold(12.),
                    Color32::LIGHT_GRAY,
                );
                if self.spec.is_some() {
                    let button = Rect::from_center_size(
                        rect.center_bottom() - Vec2::Y * (rect.height() * 0.14).clamp(55., 110.),
                        Vec2::new(130., 40.),
                    );
                    painter.text(
                        button.center(),
                        Align2::CENTER_CENTER,
                        if self.canceling {
                            "Canceling…"
                        } else {
                            "Cancel"
                        },
                        theme::font_semibold(17.),
                        mint,
                    );
                    if ui
                        .interact(button, key.with("cancel"), Sense::click())
                        .clicked()
                        && !self.canceling
                    {
                        exports::cancel(id);
                        self.canceling = true;
                    }
                }
                if rect.height() > 310. {
                    painter.text(
                        rect.center_bottom() - Vec2::Y * 23.,
                        Align2::CENTER_CENTER,
                        "Keep ExoAlight open until export finishes.",
                        theme::font_semibold(if rect.width() < 300. { 10. } else { 12. }),
                        white,
                    );
                }
            });
    }

    fn finish(&mut self, ctx: &egui::Context) {
        if self.canceling {
            *self = Self::default();
            return;
        }
        if let (Some(spec), Some(Ok(v))) = (self.spec.take(), &self.latest) {
            if let Some(path) = v["path"].as_str() {
                self.review = Some(review::Review::new(
                    ctx,
                    spec,
                    path.into(),
                    v["reused"] == true,
                ));
            }
        }
    }

    fn update(&mut self, reply: Result<Value, String>) {
        self.id = reply
            .as_ref()
            .ok()
            .filter(|v| v["progress"] != 100)
            .and_then(|v| v["id"].as_str().map(String::from));
        self.next = self
            .id
            .as_ref()
            .map(|_| Instant::now() + Duration::from_millis(100));
        self.latest = Some(reply);
    }
}

pub(crate) fn element(p: &Project, l: &state::Layer) -> Result<Project, String> {
    if l.kind != state::LayerKind::Media {
        return Err("Select a media layer".into());
    }
    let mut element = p.clone();
    element.title = l.name.clone();
    element.tracks.retain(|t| t.id == l.id);
    element.media.retain(|m| {
        element
            .tracks
            .iter()
            .any(|t| t.clips.iter().any(|c| c.media_id == m.id))
    });
    element.metadata.retain(|k, _| {
        k == state::BACKGROUND_METADATA_KEY || element.media.iter().any(|m| k.ends_with(&m.id))
    });
    let mut layer = l.clone();
    layer.binding = None;
    element.metadata.insert(
        "exoalign.editor.layers".into(),
        serde_json::to_value([layer]).map_err(|e| e.to_string())?,
    );
    element
        .metadata
        .insert("exoalign.library.element".into(), true.into());
    element.metadata.insert(
        state::PLAYHEAD_METADATA_KEY.into(),
        serde_json::json!((l.start_sec * p.frame_rate.numerator as f32
            / p.frame_rate.denominator as f32)
            .round() as u64),
    );
    Ok(element)
}

impl MotionApp {
    pub(super) fn export_composition(
        &mut self,
        ctx: &egui::Context,
        format: Format,
        width: u32,
        height: u32,
    ) {
        if self.output.busy() {
            self.status = "Another export is running".into();
            return;
        }
        let Some(s) = self.editor.as_mut() else {
            return;
        };
        s.playing = false;
        if !self.project_name.trim().is_empty() {
            s.project.title = self.project_name.trim().to_owned()
        }
        if let Err(e) = s.sync_project() {
            self.output.latest = Some(Err(e));
            return;
        }
        let mut project = s.project.clone();
        let ext = match format {
            Format::Project => "zip",
            Format::Mp4 => "mp4",
            Format::Gif => "gif",
            Format::Png | Format::Sequence => return,
        };
        if format != Format::Project {
            project.width = width;
            project.height = height;
        }
        self.output = Queue::default();
        if format != Format::Project {
            let fps =
                f64::from(project.frame_rate.numerator) / f64::from(project.frame_rate.denominator);
            self.output.spec = Some(review::Spec {
                title: project.title.clone(),
                size: [width, height],
                duration: project.duration_frames.max(1) as f64 / fps,
                fps,
                gif: format == Format::Gif,
            });
        }
        self.output.started = Some(Instant::now());
        self.output.update(exports::submit_preview(project, ext));
        ctx.request_repaint();
    }

    pub(super) fn poll_output(&mut self, ctx: &egui::Context) {
        if let Some(s) = &mut self.editor {
            if std::mem::take(&mut s.save_element) {
                if self.output.busy() {
                    s.status = Some("Wait for the current export to finish".into())
                } else {
                    match s
                        .sync_project()
                        .and_then(|()| element(&s.project, s.selected().ok_or("Select a layer")?))
                    {
                        Ok(p) => {
                            self.projects_loaded = false;
                            self.status = match exports::save_element(p) {
                                Ok(_) => "Saved to My Elements".into(),
                                Err(e) => format!("Could not save element: {e}"),
                            };
                            s.status = Some(self.status.clone());
                        }
                        Err(e) => s.status = Some(e),
                    }
                }
            }
        }
        if let Some(id) = &self.output.id {
            if self.output.next.is_none_or(|time| Instant::now() >= time) {
                self.output.update(exports::status(id));
                if self.output.id.is_none() {
                    self.output.finish(ctx);
                }
            }
            if let Some(next) = self.output.next {
                ctx.request_repaint_after(next.saturating_duration_since(Instant::now()));
            }
        } else if !self.output.checked && self.page == ProjectPage::Editor {
            self.output.checked = true;
            self.available_storage = exports::available();
        }
        if self.output.id.is_some() {
            self.output.show_progress(ctx);
            return;
        }
        if let Some(review) = &mut self.output.review {
            if review.show(ctx) {
                self.output = Queue::default();
                ctx.request_repaint();
            }
            return;
        }
        if let Some(reply) = &self.output.latest {
            let mut close = false;
            let modal = egui::Modal::new(egui::Id::unique("export-progress")).show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 54.).clamp(158., 360.));
                ui.spacing_mut().item_spacing.y = 11.;
                match reply {
                    Ok(v) if v["progress"] == 100 => {
                        ui.heading("Export complete");
                        ui.label(v["path"].as_str().unwrap_or_default());
                        ui.label(format!(
                            "{:.2} MB",
                            v["bytes"].as_u64().unwrap_or(0) as f64 / 1e6
                        ));
                    }
                    Ok(_) => {
                        ui.label("Export status unavailable");
                    }
                    Err(e) => {
                        ui.heading("Export failed");
                        ui.label(e);
                    }
                }
                if !self.output.busy() && ui.button("Done").clicked() {
                    close = true
                }
            });
            if close || (modal.should_close() && !self.output.busy()) {
                self.output.latest = None;
                self.output.checked = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_zip_export_completes_without_http_and_keeps_the_editor_open() {
        crate::server::with_temporary_library(|| {
            let ctx = egui::Context::default();
            let mut app = MotionApp::default();
            let project = crate::server::create_project(
                &serde_json::json!({"title":"Native ZIP","width":320,"height":240,"fps":30}),
            )
            .unwrap();
            let id = project.id.clone();
            app.install_project(&ctx, (project, String::new()), None, "Ready");
            app.editor.as_mut().unwrap().add_layer(
                state::LayerKind::Shape,
                "Circle",
                "Circle",
                Color32::WHITE,
            );
            let expected = serde_json::to_value(&app.editor.as_ref().unwrap().layers).unwrap();
            assert_eq!(expected.as_array().unwrap().len(), 1);
            app.export_composition(&ctx, Format::Project, 64, 64);
            assert!(app.output.busy());
            let start = Instant::now();
            while app.output.busy() {
                assert!(start.elapsed() < Duration::from_secs(30));
                std::thread::sleep(Duration::from_millis(50));
                ctx.run_ui(Default::default(), |_| app.poll_output(&ctx))
                    .drop_without_applying_deltas();
            }
            let reply = app.output.latest.as_ref().unwrap().as_ref().unwrap();
            assert_eq!(reply["progress"], 100);
            let bytes = std::fs::read(reply["path"].as_str().unwrap()).unwrap();
            let restored = crate::archive::read(&bytes).unwrap();
            assert_eq!((restored.width, restored.height), (320, 240));
            assert_eq!(restored.metadata[state::LAYERS_METADATA_KEY], expected);
            assert_eq!(app.editor.as_ref().unwrap().project.id, id);
        });
    }
}
