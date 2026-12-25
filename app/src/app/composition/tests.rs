use super::*;
use crate::state::{AddSubTab, LAYERS_METADATA_KEY};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::path::Path;

fn movie() -> Asset {
    let data = include_bytes!("../../server/tests/silent.mp4");
    Asset::from_url(
        "Example.mp4",
        &format!("data:video/mp4;base64,{}", STANDARD.encode(data)),
    )
    .unwrap()
}
fn form(asset: Asset) -> New {
    let mut draft = Form::default();
    draft.choose(asset, true);
    New {
        element: false,
        title: "New Project 1".into(),
        default_title: "New Project 1".into(),
        draft,
    }
}

#[test]
fn composition_auto_import_optional_layer_and_settings_undo() {
    let ctx = egui::Context::default();
    let mut new = form(movie());
    let original = new.draft.size;
    assert_eq!(original, [64, 64]);
    let Document::WithMedia(project) = new.document(&ctx).unwrap() else {
        panic!()
    };
    assert_eq!(project.tracks.len(), 1);
    assert_eq!(project.media.len(), 1);
    assert_eq!(
        project.metadata[LAYERS_METADATA_KEY]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        project.tracks[0].clips[0].duration_frames,
        project.duration_frames
    );
    let mut state = EditorState::new(project.clone(), None);
    let mut cfg = Form::for_editor(&state);
    assert!(matches!(cfg.sizing, Sizing::Auto));
    cfg.size = [1080, 1920];
    cfg.fps.numerator *= 2;
    cfg.color = [2, 34, 56, 255];
    cfg.sizing = Sizing::Ratio(1);
    cfg.apply(&mut state).unwrap();
    state.sync_project().unwrap();
    assert_eq!(state.project.duration_frames, project.duration_frames * 2);
    assert_eq!(
        state.project.tracks[0].clips[0].duration_frames,
        state.project.duration_frames
    );
    assert_eq!(background(&state.project), Some(cfg.color));
    state.undo();
    state.sync_project().unwrap();
    assert_eq!([state.project.width, state.project.height], original);
    assert_eq!(state.project.frame_rate, project.frame_rate);
    assert_eq!(state.project.media, project.media);
    assert_eq!(state.project.duration_frames, project.duration_frames);
    state.redo();
    assert_eq!(state.project.width, 1080);
    new.draft.include = false;
    let Document::Blank(opts) = new.document(&ctx).unwrap() else {
        panic!()
    };
    assert_eq!(opts["auto_size"], true);
    assert_eq!(opts["draft"], true);
    assert_eq!(opts["width"], original[0]);
    assert_eq!(opts["height"], original[1]);
}

#[test]
fn composition_nonstandard_still_uses_exact_size_and_no_duplicate_layer() {
    let ctx = egui::Context::default();
    let mut stream = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(17, 93)
        .write_to(&mut stream, image::ImageFormat::Png)
        .unwrap();
    let file = Asset::from_url(
        "Tall.png",
        &format!(
            "data:image/png;base64,{}",
            STANDARD.encode(stream.into_inner())
        ),
    )
    .unwrap();
    let new = form(file);
    assert_eq!(new.draft.size, [17, 93]);
    let Document::WithMedia(p) = new.document(&ctx).unwrap() else {
        panic!()
    };
    let mut s = EditorState::new(p, None);
    let mut cfg = Form::for_editor(&s);
    cfg.choose(movie(), false);
    assert!(cfg.media.is_none());
    cfg.apply(&mut s).unwrap();
    assert_eq!(s.project.width, 64);
    assert_eq!(s.project.media.len(), 1);
    assert_eq!(s.layers.len(), 1);
    assert_eq!(s.layers[0].name, "Tall.png");
    assert_eq!(s.project.media[0].width, Some(17));
}

#[test]
fn composition_first_edit_and_back_in_one_frame_persists_and_blank_stays_hidden() {
    crate::server::with_temporary_library(|| {
        let mut app = MotionApp::default();
        let ctx = egui::Context::default();
        let run = |app: &mut MotionApp| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(360., 716.))),
                    ..Default::default()
                },
                |ui| eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest()),
            )
            .drop_without_applying_deltas()
        };
        let mut blank = form(movie());
        blank.draft.include = false;
        start(&ctx, &mut app, blank.document(&ctx).unwrap());
        app.exit.to_library = true;
        run(&mut app);
        assert!(app.editor.is_none());
        assert_eq!(
            crate::server::list_projects().unwrap()["projects"],
            serde_json::json!([])
        );
        start(&ctx, &mut app, blank.document(&ctx).unwrap());
        let s = app.editor.as_mut().unwrap();
        let id = s.project.id.clone();
        movie().insert(&ctx, s).unwrap();
        app.exit.to_library = true;
        assert!(app.exit_pending());
        run(&mut app);
        assert!(app.editor.is_none());
        let doc = crate::server::open_project_from_library(&id).unwrap();
        assert_eq!(doc.tracks.len(), 1);
        assert_eq!(doc.metadata[LAYERS_METADATA_KEY][0]["name"], "Example.mp4");
        let xml = crate::server::projects_dir().join(format!("{id}.xml"));
        assert_eq!(
            crate::archive::read(&std::fs::read(xml).unwrap()).unwrap(),
            doc
        );
        assert_eq!(
            crate::server::list_projects().unwrap()["projects"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    });
}

#[test]
fn composition_rejected_save_stays_in_editor_and_can_retry() {
    crate::server::with_temporary_library(|| {
        let ctx = egui::Context::default();
        let mut app = MotionApp::default();
        let mut new = form(movie());
        new.draft.include = false;
        start(&ctx, &mut app, new.document(&ctx).unwrap());
        let state = app.editor.as_mut().unwrap();
        let id = state.project.id.clone();
        movie().insert(&ctx, state).unwrap();
        let path = crate::server::projects_dir().join(format!("{id}.xml"));
        std::fs::create_dir(&path).unwrap();
        app.exit.to_library = true;
        let frame = |app: &mut MotionApp| {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest())
            })
            .drop_without_applying_deltas()
        };
        frame(&mut app);
        assert!(app.exit.error.is_some());
        assert!(app.editor.as_ref().unwrap().dirty);
        std::fs::remove_dir(&path).unwrap();
        frame(&mut app);
        assert!(app.editor.is_none() && path.is_file());
    })
}

fn scene(ctx: &egui::Context, name: &str, project: Project) -> MotionApp {
    let mut app = MotionApp {
        projects_loaded: true,
        theme_mode: theme::ThemeMode::Dark,
        ..Default::default()
    };
    if name == "home" || name == "auto" {
        app.create_dialog = true;
        if name == "auto" {
            app.composition.new = Some(form(movie()));
        }
        return app;
    }
    app.install_project(ctx, (project, String::new()), None, "");
    app.session_sync_enabled = false;
    let state = app.editor.as_mut().unwrap();
    state.seek((state.duration_sec * 0.5).min(2.3));
    state.show_grid = false;
    if matches!(
        name,
        "audio" | "menu" | "music" | "media" | "video" | "library" | "songs" | "all-media"
    ) {
        state.select_layer(Some(state.layers[0].id.clone()));
        if matches!(name, "audio" | "music" | "library" | "songs") {
            crate::audio::extract(state).unwrap();
        }
        state.inspector_open = true;
        state.tab = InspectorTab::LayerActions;
        if matches!(name, "music" | "media" | "library" | "songs" | "all-media") {
            state.select_layer(None);
            state.inspector_open = true;
            state.tab = InspectorTab::Add;
            state.add_tab = if matches!(name, "music" | "library" | "songs") {
                AddSubTab::Audio
            } else {
                AddSubTab::Media
            };
        }
    } else {
        state.select_layer(None);
        state.inspector_open = false;
        match name {
            "settings" => app.composition.settings = Some(Form::for_editor(state)),
            "export" => {
                app.composition.share = Some(Share {
                    format: Format::Mp4,
                    pixels: None,
                })
            }
            _ => (),
        }
    }
    app.inspector_selection = state.selected_layer.clone();
    app
}

fn capture(name: &str, size: Vec2, folder: Option<&Path>, clip: &Asset) -> Vec<String> {
    use egui::epaint::{ImageData, Primitive};
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let Document::WithMedia(p) = form(clip.clone()).document(&ctx).unwrap() else {
        panic!()
    };
    let mut app = scene(&ctx, name, p);
    let mut textures = std::collections::HashMap::<egui::TextureId, egui::ColorImage>::new();
    let mut labels = Vec::new();
    let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
    let mut frame = 0;
    let mut click = 0;
    let mut tap = None;
    let mut pressed_labels = 0;
    loop {
        let mut events = vec![];
        if name == "menu" && click == 0 && frame >= 3 {
            tap = Some(pos2(size.x - 20., 19.));
        }
        if let Some(pos) = tap.take() {
            events.push(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            click = frame;
            pressed_labels += 1;
        }
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(0.05 * frame as f64),
                events,
                ..Default::default()
            },
            |ui| {
                if app.page == ProjectPage::Editor {
                    app.editor_ui(ui, &ctx, 0.016);
                    crate::media::overlay(&ctx, app.editor.as_mut().unwrap());
                } else {
                    app.home_ui(ui, &ctx);
                }
            },
        );
        if folder.is_some() {
            for (id, deltas) in &out.textures_delta.set {
                for delta in deltas {
                    let ImageData::Color(src) = &delta.image;
                    if let Some([x, y]) = delta.pos {
                        let dest = textures.get_mut(id).unwrap();
                        for j in 0..src.height() {
                            for i in 0..src.width() {
                                dest[(i + x, j + y)] = src[(i, j)];
                            }
                        }
                    } else {
                        textures.insert(*id, src.as_ref().clone());
                    }
                }
            }
        }
        frame += 1;
        if frame >= 3 && frame >= click + 3 {
            let target = match (name, pressed_labels) {
                ("library" | "songs" | "all-media", 0) => Some("View All"),
                ("songs", 1) => Some("Songs"),
                ("rename", 0) => Some("New Project 1"),
                _ => None,
            };
            if let Some(target) = target {
                tap = out.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == target => {
                        Some(t.pos + 0.5 * t.galley.size())
                    }
                    _ => None,
                });
            }
        }
        let pending = folder.is_some()
            && app.editor.as_ref().is_some_and(|s| {
                s.project.tracks.iter().any(|t| {
                    t.kind == exoalight_shared::project::TrackKind::Video
                        && !s.image_previews.contains_key(&t.id)
                })
            });
        if frame < 5 || frame < click + 4 || tap.is_some() || (pending && frame < 160) {
            out.drop_without_applying_deltas();
            if pending {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            continue;
        }
        for shape in &out.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                let bounds = Rect::from_min_size(t.pos, t.galley.size());
                if bounds.intersects(shape.clip_rect) {
                    labels.push(t.galley.text().to_owned());
                }
            }
        }
        let mut img = image::RgbaImage::new(size.x as u32, size.y as u32);
        for prim in ctx.tessellate(out.shapes.clone(), out.pixels_per_point) {
            let Primitive::Mesh(m) = prim.primitive else {
                continue;
            };
            assert!(m.is_valid() && m.vertices.iter().all(|v| v.pos.is_finite()));
            if folder.is_some() {
                let tex = &textures[&m.texture_id];
                for tri in m.indices.chunks_exact(3) {
                    let v = [0, 1, 2].map(|i| m.vertices[tri[i] as usize]);
                    crate::export::raster(&mut img, tex, prim.clip_rect.intersect(screen), v);
                }
            }
        }
        if let Some(folder) = folder {
            assert!(
                !pending,
                "{name}-{size:?}: missing decoded MP4 frame, {:?}",
                app.editor.as_ref().and_then(|s| s.status.as_ref())
            );
            img.save(folder.join(format!("{}-{}.png", name, size.x)))
                .unwrap();
        }
        out.drop_without_applying_deltas();
        break;
    }
    labels
}

#[test]
fn composition_responsive_layouts_and_media_actions() {
    let folder = std::env::var_os("EXOALIGHT_UI_CAPTURE").map(std::path::PathBuf::from);
    let video = if let Some(file) = std::env::var_os("EXOALIGHT_MEDIA_FIXTURE") {
        Asset::from_url(
            "videoplayback.mp4",
            &format!(
                "data:video/mp4;base64,{}",
                STANDARD.encode(std::fs::read(file).unwrap())
            ),
        )
        .unwrap()
    } else {
        movie()
    };
    let mut failures = vec![];
    for (w, h) in [
        (360, 716),
        (258, 574),
        (435, 526),
        (540, 662),
        (768, 1024),
        (1280, 800),
    ] {
        if folder.is_none() && w != 360 && w != 1280 {
            continue;
        }
        for name in [
            "home",
            "settings",
            "export",
            "audio",
            "menu",
            "media",
            "music",
            "video",
            "auto",
            "base",
            "library",
            "songs",
            "all-media",
            "rename",
        ] {
            if name == "menu" && w > 600 {
                continue;
            }
            if folder.is_none()
                && !matches!(name, "home" | "settings" | "export" | "menu" | "audio")
            {
                continue;
            }
            if let Ok(only) = std::env::var("EXOALIGHT_SCENES") {
                if !only.contains(&format!("{name}-{w},")) {
                    continue;
                }
            }
            let labels = capture(name, vec2(w as f32, h as f32), folder.as_deref(), &video);
            for &label in match name {
                "home" => &["PROJECT", "ELEMENT", "CREATE PROJECT"][..],
                "settings" => &["Resolution", "Apply"][..],
                "export" => &["Video", "GIF", "Project ZIP", "Export"][..],
                "audio" => &["Presets"][..],
                "menu" => &["Extract Audio", "Media Info", "Convert to Outline"][..],
                "music" | "media" => &["View All", "Files"][..],
                "library" => &["Songs", "Albums", "Artists", "Genres"][..],
                "songs" => &["Songs", "Files"][..],
                "all-media" => &["Media", "Files"][..],
                _ => &[][..],
            } {
                if !labels.iter().any(|v| v == label) {
                    failures.push(format!("{} {w}: missing {} in {:?}", name, label, labels));
                    break;
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn create_actions_stay_visible_and_clickable_above_short_window_edge() {
    crate::server::with_temporary_library(|| {
        for (w, h) in [
            (435., 526.),
            (540., 662.),
            (360., 716.),
            (258., 320.),
            (1280., 800.),
        ] {
            for element in [false, true] {
                let ctx = egui::Context::default();
                theme::apply_light(&ctx);
                let mut app = MotionApp {
                    create_dialog: true,
                    ..Default::default()
                };
                let mut new = form(movie());
                new.element = element;
                app.composition.new = Some(new);
                let mut action = None;
                let mut close = None;
                for _ in 0..4 {
                    let output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h))),
                            ..Default::default()
                        },
                        |_| create(&ctx, &mut app),
                    );
                    for shape in &output.shapes {
                        match &shape.shape {
                            egui::Shape::Text(t)
                                if t.galley.text()
                                    == if element {
                                        "CREATE ELEMENT"
                                    } else {
                                        "CREATE PROJECT"
                                    } =>
                            {
                                action = Some((shape.clip_rect, t.pos + t.galley.size() * 0.5));
                            }
                            egui::Shape::Rect(r)
                                if r.rect.is_positive()
                                    && (r.rect.width() - 46.).abs() < 1.
                                    && (r.rect.height() - 46.).abs() < 1. =>
                            {
                                close = Some(r.rect)
                            }
                            _ => {}
                        }
                    }
                    output.drop_without_applying_deltas();
                }
                let (button, center) = action.expect("primary action");
                let cancel =
                    close.unwrap_or_else(|| panic!("close button {w}x{h}, action {button:?}"));
                assert!(
                    button.width() >= 140. && button.height() >= 44.,
                    "{button:?}"
                );
                assert!((button.center() - center).length() < 2.);
                assert!(
                    cancel.right() < button.left() && cancel.bottom() <= h && button.bottom() <= h
                );
                for pressed in [true, false] {
                    let pos = if w == 435. || w == 540. {
                        center
                    } else {
                        cancel.center()
                    };
                    ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h))),
                            events: vec![
                                egui::Event::PointerMoved(pos),
                                egui::Event::PointerButton {
                                    pos,
                                    button: egui::PointerButton::Primary,
                                    pressed,
                                    modifiers: egui::Modifiers::NONE,
                                },
                            ],
                            ..Default::default()
                        },
                        |_| create(&ctx, &mut app),
                    )
                    .drop_without_applying_deltas();
                }
                assert!(!app.create_dialog);
                assert_eq!(app.editor.is_some(), w == 435. || w == 540.);
            }
        }
    });
}
