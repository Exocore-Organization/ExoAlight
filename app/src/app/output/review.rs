//! Small, seekable preview of the actual encoder output. No frame list, no
//! duplicate movie in memory. Dropping the review releases audio and video.
use super::*;
use egui::{Align2, Pos2, Rect, Sense, Stroke};
use std::sync::mpsc::{self, Receiver, TryRecvError};

const PANEL: Color32 = Color32::from_rgb(31, 35, 57);
const INK: Color32 = Color32::from_rgb(20, 22, 33);
const BUTTON: Color32 = Color32::from_rgb(51, 55, 80);
const WHITE: Color32 = Color32::WHITE;
const MINT: Color32 = Color32::from_rgb(24, 232, 174);

pub(super) struct Spec {
    pub title: String,
    pub size: [u32; 2],
    pub duration: f64,
    pub fps: f64,
    pub gif: bool,
}

struct Audio {
    _device: rodio::MixerDeviceSink,
    player: rodio::Player,
}

impl Audio {
    fn play(path: &std::path::Path, start: f64) -> Result<Option<Self>, String> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let Ok(decoder) = rodio::Decoder::try_from(file) else {
            return Ok(None);
        };
        let device = rodio::DeviceSinkBuilder::open_default_sink()
            .map_err(|_| "Audio output unavailable")?;
        let player = rodio::Player::connect_new(device.mixer());
        player.pause();
        player.append(decoder);
        if start > 0. {
            player
                .try_seek(Duration::from_secs_f64(start))
                .map_err(|_| "Could not seek audio")?;
        }
        player.play();
        Ok(Some(Self {
            _device: device,
            player,
        }))
    }
}

pub(super) struct Review {
    spec: Spec,
    path: PathBuf,
    decoder: Option<crate::media::PreviewDecoder>,
    texture: Option<egui::TextureHandle>,
    audio: Option<Audio>,
    anchor: Option<(Instant, f64)>,
    position: f64,
    saving: Option<Receiver<Result<PathBuf, String>>>,
    saved: Option<PathBuf>,
    note: String,
    share: bool,
}

impl Review {
    pub fn new(ctx: &egui::Context, mut spec: Spec, path: PathBuf, reused: bool) -> Self {
        // Bound preview decode work independently of the output resolution.
        spec.fps = spec.fps.clamp(1., 30.);
        let scale = (720. / *spec.size.iter().max().unwrap() as f64).min(1.);
        let size = spec
            .size
            .map(|v| (v as f64 * scale).round().max(1.) as usize);
        let decoder =
            crate::media::PreviewDecoder::preview(ctx, path.clone(), size, spec.fps, spec.duration);
        let note = match &decoder {
            Err(e) => e.clone(),
            _ if reused => "Reused completed export".into(),
            _ => String::new(),
        };
        Self {
            spec,
            path,
            decoder: decoder.ok(),
            texture: None,
            audio: None,
            anchor: None,
            position: 0.,
            saving: None,
            saved: None,
            note,
            share: false,
        }
    }
    fn pause(&mut self) {
        self.anchor = None;
        self.audio = None;
    }
    fn toggle(&mut self) {
        if self.anchor.is_some() {
            self.pause();
            return;
        }
        if self.position >= self.spec.duration {
            self.position = 0.;
        }
        if !self.spec.gif {
            match Audio::play(&self.path, self.position) {
                Ok(audio) => self.audio = audio,
                Err(e) => self.note = e,
            }
        }
        self.anchor = Some((Instant::now(), self.position));
    }
    fn tick(&mut self, ctx: &egui::Context) {
        if let Some((at, start)) = self.anchor {
            self.position = start + at.elapsed().as_secs_f64();
            if let Some(sound) = &self.audio {
                let t = sound.player.get_pos().as_secs_f64();
                if !sound.player.empty() && t > start && (self.position - t).abs() < 0.25 {
                    self.position = t;
                }
            }
            if self.position >= self.spec.duration {
                self.position = self.spec.duration;
                self.pause();
            }
            ctx.request_repaint_after(Duration::from_secs_f64(1. / self.spec.fps));
        }
        if let Some(decoder) = &mut self.decoder {
            let time = self.position.min((self.spec.duration - 0.001).max(0.));
            match decoder.frame_at(time, self.spec.fps, self.anchor.is_some(), 1.) {
                Ok(Some(frame)) => {
                    if let Some(tex) = &mut self.texture {
                        tex.set(frame, egui::TextureOptions::LINEAR)
                    } else {
                        self.texture = Some(ctx.load_texture(
                            "export-review",
                            frame,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    self.pause();
                    self.note = e;
                    self.decoder = None;
                }
            }
        }
        if let Some(rx) = &self.saving {
            let result = match rx.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err("Could not save this export".into()),
            };
            self.saving = None;
            match result {
                Ok(path) => {
                    self.note = format!(
                        "Saved to {} · {}",
                        if cfg!(target_os = "android") {
                            "DCIM/ExoAlight"
                        } else {
                            "Exports"
                        },
                        path.file_name().unwrap_or_default().to_string_lossy()
                    );
                    self.saved = Some(path);
                }
                Err(e) => self.note = e,
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.saving.is_some()
    }

    fn save(&mut self, ctx: &egui::Context) {
        if self.busy() || self.saved.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let path = self.path.clone();
        let title = self.spec.title.clone();
        let ctx = ctx.clone();
        self.saving = Some(rx);
        self.note = "Saving…".into();
        std::thread::spawn(move || {
            let _ = tx.send(exports::save_preview(&path, &title));
            ctx.request_repaint();
        });
    }

    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        self.tick(ctx);
        let mut close = false;
        let screen = ctx.content_rect();
        let id = egui::Id::unique("share-render");
        let modal = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).default_size(screen.size()))
            .frame(egui::Frame::NONE.fill(INK))
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
                let (w, h) = (rect.width(), rect.height());
                let x = rect.center().x;
                let center = |y| Pos2::new(x, rect.top() + y);
                let painter = ui.painter().clone();
                let head = (h * 0.08).clamp(36., 54.);
                let footer = (h * 0.24).clamp(112., 188.).min(h * 0.42);
                let bottom = h - footer;
                let controls = (h * 0.09).clamp(36., 58.);
                let width = w.min(760.);
                painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(w, head)), 0., PANEL);
                painter.text(
                    center(head * 0.5),
                    Align2::CENTER_CENTER,
                    if self.spec.gif {
                        "Share GIF"
                    } else {
                        "Share Video"
                    },
                    theme::font_bold(18.),
                    WHITE,
                );
                let area = Rect::from_center_size(
                    center((head + bottom - controls) * 0.5),
                    Vec2::new(w - 24., (bottom - controls - head - 26.).max(1.)),
                );
                if let Some(texture) = &self.texture {
                    let s = texture.resolution_vec2();
                    let image = Rect::from_center_size(
                        area.center(),
                        s * (area.width() / s.x).min(area.height() / s.y),
                    );
                    painter.image(
                        texture.id(),
                        image,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                        WHITE,
                    );
                    if ui
                        .interact(image, id.with("video"), Sense::click())
                        .clicked()
                    {
                        self.toggle();
                    }
                } else if self.decoder.is_some() {
                    egui::Spinner::new()
                        .color(MINT)
                        .paint_at(ui, Rect::from_center_size(area.center(), Vec2::splat(26.)));
                } else {
                    painter.text(
                        area.center(),
                        Align2::CENTER_CENTER,
                        "Preview unavailable",
                        theme::font_semibold(15.),
                        WHITE,
                    );
                }
                let bar = Rect::from_center_size(
                    center(bottom - controls * 0.5),
                    Vec2::new(width - 32., controls),
                );
                let play = bar.left_center() + Vec2::X * 14.;
                let icon = if self.anchor.is_some() {
                    widgets::Icon::Pause
                } else {
                    widgets::Icon::Play
                };
                widgets::paint_icon(
                    &painter,
                    icon,
                    Rect::from_center_size(play, Vec2::splat(22.)),
                    WHITE,
                );
                if ui
                    .interact(
                        Rect::from_center_size(play, Vec2::splat(38.)),
                        id.with("play"),
                        Sense::click(),
                    )
                    .clicked()
                {
                    self.toggle();
                }
                let mut seek = bar;
                seek.min.x += 50.;
                let hit = ui.interact(seek, id.with("seek"), Sense::click_and_drag());
                if hit.clicked() || hit.dragged() {
                    if let Some(p) = hit.interact_pointer_pos() {
                        self.pause();
                        ctx.request_repaint();
                        self.position = self.spec.duration
                            * f64::from(((p.x - seek.left()) / seek.width()).clamp(0., 1.));
                    }
                }
                let here = seek.left_center()
                    + Vec2::X * seek.width() * (self.position / self.spec.duration) as f32;
                painter.line_segment(
                    [seek.left_center(), seek.right_center()],
                    Stroke::new(2., BUTTON),
                );
                painter.line_segment([seek.left_center(), here], Stroke::new(2., MINT));
                painter.circle_filled(here, 6., MINT);
                painter.rect_filled(
                    Rect::from_min_max(rect.left_top() + Vec2::Y * bottom, rect.max),
                    0.,
                    PANEL,
                );
                let info = Rect::from_center_size(
                    center(bottom + footer * 0.13),
                    Vec2::new(width - 24., 20.),
                );
                let note = if self.note.is_empty() {
                    format!(
                        "{} / {}",
                        clock(self.position as u64),
                        clock(self.spec.duration.ceil() as u64)
                    )
                } else {
                    self.note.clone()
                };
                let text =
                    painter.layout_no_wrap(note, theme::font_semibold(11.), Color32::LIGHT_GRAY);
                painter.with_clip_rect(info).galley(
                    Pos2::new(
                        (info.center().x - text.size().x * 0.5).max(info.left()),
                        info.center().y - text.size().y * 0.5,
                    ),
                    text,
                    Color32::LIGHT_GRAY,
                );
                if !self.note.is_empty() {
                    ui.interact(info, id.with("info"), Sense::hover())
                        .on_hover_text(&self.note);
                }
                let span = (width - 38.).min(400.);
                let button = |ui: &mut egui::Ui, side: f32, label: &str, icon: widgets::Icon| {
                    let b = Rect::from_center_size(
                        center(bottom + footer * 0.44) + Vec2::X * side * span * 0.25,
                        Vec2::new(span * 0.5 - 8., (footer * 0.34).min(57.)),
                    );
                    let r = ui.interact(b, id.with(side as i32), Sense::click());
                    painter.rect_filled(
                        b,
                        6.,
                        if r.hovered() {
                            Color32::from_rgb(65, 70, 99)
                        } else {
                            BUTTON
                        },
                    );
                    let offset = if b.width() > 104. { 14. } else { 0. };
                    if offset > 0. {
                        widgets::paint_icon(
                            &painter,
                            icon,
                            Rect::from_center_size(b.center() - Vec2::X * 29., Vec2::splat(20.)),
                            WHITE,
                        );
                    }
                    painter.text(
                        b.center() + Vec2::X * offset,
                        Align2::CENTER_CENTER,
                        label,
                        theme::font_semibold(16.),
                        WHITE,
                    );
                    r.clicked()
                };
                if button(
                    ui,
                    -1.,
                    if self.saved.is_some() {
                        "Saved"
                    } else {
                        "Save"
                    },
                    widgets::Icon::Save,
                ) {
                    self.save(ctx);
                }
                if button(ui, 1., "Share", widgets::Icon::Export) {
                    self.pause();
                    self.share = true;
                }
                let done =
                    Rect::from_center_size(center(bottom + footer * 0.81), Vec2::new(130., 38.));
                painter.text(
                    done.center(),
                    Align2::CENTER_CENTER,
                    "CLOSE",
                    theme::font_bold(14.),
                    WHITE,
                );
                close = ui
                    .interact(done, id.with("close"), Sense::click())
                    .clicked();
            });
        if self.share {
            let file = self.saved.as_ref().unwrap_or(&self.path);
            let shown = egui::Modal::new(id.with("share")).show(ctx, |ui| {
                ui.heading("Share a copy");
                if ui.button("Copy file path").clicked() {
                    ctx.copy_text(file.display().to_string());
                    self.note = "Copied file path".into();
                    self.share = false;
                }
                if ui.button("Show in file manager").clicked() {
                    if let Err(e) = reveal(file) {
                        self.note = e;
                    }
                    self.share = false;
                }
                if ui.button("Back").clicked() {
                    self.share = false;
                }
            });
            if shown.should_close() {
                self.share = false;
            }
            return false;
        }
        (close || modal.should_close()) && !self.busy()
    }
}

#[cfg(target_os = "android")]
fn reveal(_path: &std::path::Path) -> Result<(), String> {
    crate::android::with_activity("No Android file manager available", |env, activity| {
        env.call_method(activity, "showExports", "()V", &[])
            .map(|_| ())
    })
}

#[cfg(not(target_os = "android"))]
fn reveal(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let child = std::process::Command::new("explorer.exe")
        .arg("/select,")
        .arg(path)
        .spawn();
    #[cfg(target_os = "macos")]
    let child = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let child = std::process::Command::new("xdg-open")
        .arg(path.parent().ok_or("Missing folder")?)
        .spawn();
    let mut child = child.map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn draw(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        click: Option<Pos2>,
    ) -> Vec<(String, Pos2)> {
        let mut events = vec![];
        if let Some(pos) = click {
            events.push(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                events.push(egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                });
            }
        }
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |_| app.poll_output(ctx),
        );
        let mut labels = vec![];
        for shape in &out.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                labels.push((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5));
            }
        }
        out.drop_without_applying_deltas();
        labels
    }
    fn wait(ctx: &egui::Context, app: &mut MotionApp, size: Vec2) {
        let start = Instant::now();
        while app.output.busy()
            || app
                .output
                .review
                .as_ref()
                .is_some_and(|r| r.texture.is_none() && r.decoder.is_some())
        {
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(12));
            draw(ctx, app, size, None);
        }
        if let Some(Err(ref e)) = app.output.latest {
            panic!("{e}");
        }
    }
    #[test]
    fn render_review_save_close_reuse_change_and_cancel() {
        crate::server::with_temporary_library(|| {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = MotionApp::default();
            let mut p = crate::server::create_project(
                &serde_json::json!({"title":"Share check","width":320,"height":240,"fps":30}),
            )
            .unwrap();
            p.duration_frames = 15;
            app.install_project(&ctx, (p, String::new()), None, "Ready");
            let st = app.editor.as_mut().unwrap();
            st.add_layer(state::LayerKind::Shape, "Card", "Rectangle", Color32::RED);
            st.duration_sec = 0.5;
            st.layers[0].end_sec = 0.5;
            let exports_dir = crate::server::projects_dir().join("Exports");
            let phone = Vec2::new(360., 800.);
            let label = |rows: &[(String, Pos2)], text: &str| {
                rows.iter()
                    .find(|(s, _)| s == text)
                    .unwrap_or_else(|| panic!("missing {text} in {rows:?}"))
                    .1
            };
            let mut original = PathBuf::new();
            for (i, (width, height)) in [(360., 800.), (768., 1024.), (1280., 800.)]
                .into_iter()
                .enumerate()
            {
                let size = Vec2::new(width, height);
                let start = Instant::now();
                app.export_composition(&ctx, Format::Mp4, 320, 240);
                wait(&ctx, &mut app, size);
                let r = app.output.review.as_ref().unwrap();
                assert!(r.texture.is_some(), "{}", r.note);
                let path = r.path.clone();
                let reused = &app.output.latest.as_ref().unwrap().as_ref().unwrap()["reused"];
                assert_eq!(*reused, i == 1);
                eprintln!(
                    "UI review {i}, reused={reused}, including preview decode {:?}",
                    start.elapsed()
                );
                let labels = draw(&ctx, &mut app, size, None);
                label(&labels, "Share Video");
                label(&labels, "Share");
                if i == 0 {
                    // Horizontal review seeks never touch the editor playhead.
                    let editor_time = app.editor.as_ref().unwrap().playhead_sec;
                    draw(&ctx, &mut app, size, Some(Pos2::new(205., 583.)));
                    assert!((app.output.review.as_ref().unwrap().position - 0.25).abs() < 0.01);
                    assert_eq!(app.editor.as_ref().unwrap().playhead_sec, editor_time);
                    original = path;
                    assert!(!exports_dir.exists());
                } else if i == 1 {
                    assert_eq!(path, original);
                    draw(&ctx, &mut app, size, Some(label(&labels, "Save")));
                    wait(&ctx, &mut app, size);
                    let r = app.output.review.as_ref().unwrap();
                    let saved = r.saved.as_ref().unwrap();
                    assert_eq!(saved.parent(), Some(exports_dir.as_path()));
                    assert_eq!(fs::read(saved).unwrap(), fs::read(&path).unwrap());
                } else {
                    assert_ne!(original, path);
                }
                draw(&ctx, &mut app, size, Some(label(&labels, "CLOSE")));
                assert!(app.output.review.is_none());
                if i == 0 {
                    app.editor.as_mut().unwrap().seek_frame(5);
                    app.editor
                        .as_mut()
                        .unwrap()
                        .project
                        .metadata
                        .insert("exoalign.edit_ms".into(), 12345.into());
                } else if i == 1 {
                    app.editor.as_mut().unwrap().layers[0].position[0] += 0.15;
                }
            }
            app.export_composition(&ctx, Format::Gif, 160, 120);
            wait(&ctx, &mut app, phone);
            let r = app.output.review.as_mut().unwrap();
            assert!(r.texture.is_some(), "{}", r.note);
            r.toggle();
            assert!(r.anchor.is_some());
            let labels = draw(&ctx, &mut app, phone, None);
            draw(&ctx, &mut app, phone, Some(label(&labels, "CLOSE")));
            assert!(app.output.review.is_none());
            app.editor.as_mut().unwrap().duration_sec = 20.;
            app.export_composition(&ctx, Format::Mp4, 640, 360);
            draw(&ctx, &mut app, phone, None);
            let labels = draw(&ctx, &mut app, phone, None);
            label(&labels, "Exporting Video");
            draw(&ctx, &mut app, phone, Some(label(&labels, "Cancel")));
            wait(&ctx, &mut app, phone);
            assert!(app.output.latest.is_none() && !app.output.reviewing());
            assert_eq!(fs::read_dir(exports_dir).unwrap().count(), 1);
            assert!(app.editor.is_some());
        });
    }

    #[test]
    fn review_can_stream_and_seek_the_aac_track() {
        use rodio::Source;
        let Some(path) = std::env::var_os("EXOALIGHT_REVIEW_FIXTURE") else {
            return;
        };
        let mut decoder = rodio::Decoder::try_from(fs::File::open(path).unwrap()).unwrap();
        assert!(decoder.by_ref().take(20000).any(|s| s.abs() > 0.001));
        decoder.try_seek(Duration::from_millis(250)).unwrap();
        assert!(decoder.next().is_some());
    }

    #[test]
    fn elapsed_time_includes_hours() {
        assert_eq!(clock(65), "01:05");
        assert_eq!(clock(3743), "1:02:23");
    }
}
