//! Home feed, animated artwork and the compact navigation shared by both clients.
use super::*;
use egui::{pos2, vec2, Align2, Rect, Sense, Stroke, Ui};
use std::f32::consts::TAU;

const NAVY: Color32 = Color32::from_rgb(30, 33, 58);
const MINT: Color32 = Color32::from_rgb(0, 250, 182);
pub(super) fn paper() -> Color32 {
    let p = theme::palette();
    if p.panel == Color32::WHITE {
        Color32::from_gray(246)
    } else {
        p.outer
    }
}
pub(super) fn ink() -> Color32 {
    let p = theme::palette();
    if p.panel == Color32::WHITE {
        NAVY
    } else {
        p.text
    }
}
fn serif(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("reading".into()))
}

#[derive(Default)]
pub(super) struct Feed {
    pub reduced: bool,
    pub show_all: bool,
    pub lesson: Option<usize>,
    pub info: Option<&'static str>,
    pub profile: bool,
    page: Option<ProjectPage>,
    since: f64,
}
impl Feed {
    pub fn progress(&mut self, ctx: &egui::Context, page: ProjectPage) -> f32 {
        let now = ctx.input(|i| i.time);
        if self.page != Some(page) {
            self.since = if self.page.is_none() { now - 1. } else { now };
            self.page = Some(page);
        }
        if self.reduced {
            return 1.;
        }
        let t = ((now - self.since) as f32 / 0.21).clamp(0., 1.);
        if t < 1. {
            ctx.request_repaint();
        }
        1. - (1. - t).powi(3)
    }
}

pub(super) fn header(ui: &mut Ui, app: &mut MotionApp) {
    let r = ui.available_rect_before_wrap();
    let p = ui.painter_at(r);
    let mid = r.center();
    let menu = Rect::from_center_size(pos2(r.left() + 25., mid.y), Vec2::splat(44.));
    for y in [-5., 0., 5.] {
        p.line_segment(
            [menu.center() + vec2(-8., y), menu.center() + vec2(8., y)],
            Stroke::new(1.65, ink()),
        );
    }
    if ui
        .interact(menu, ui.scope_id().with("home-menu"), Sense::click())
        .on_hover_text("Settings")
        .clicked()
    {
        app.settings_open = true;
    }
    let mcp = Rect::from_center_size(pos2(r.left() + 68., mid.y), vec2(43., 32.));
    app.connections.trigger(ui, mcp);
    let mid = mid + vec2(21., 0.);
    let brand = if app.remote.active() {
        app.remote.badge(
            ui,
            Rect::from_center_size(mid + vec2(0., 14.), vec2(r.width() - 146., 18.)),
            true,
        );
        mid - vec2(0., 9.)
    } else {
        mid
    };
    let name = p.text(
        brand + vec2(if r.width() >= 276. { 15. } else { 0. }, -1.),
        Align2::CENTER_CENTER,
        "ExoAlight",
        theme::font_semibold(18.),
        ink(),
    );
    if r.width() >= 276. {
        widgets::paint_icon(
            &p,
            widgets::Icon::Brand,
            Rect::from_center_size(pos2(name.left() - 18., brand.y), Vec2::splat(24.)),
            ink(),
        );
    }
    let avatar = pos2(r.right() - 25., mid.y);
    p.circle_filled(avatar, 15., Color32::from_rgb(94, 99, 118));
    p.circle_stroke(avatar - vec2(0., 4.), 4., Stroke::new(1.3, Color32::WHITE));
    p.add(egui::Shape::line(
        (0..=20)
            .map(|i| {
                avatar
                    + vec2(0., 8.)
                    + Vec2::angled(std::f32::consts::PI * (1. + i as f32 / 20.)) * 6.4
            })
            .collect(),
        Stroke::new(1.3, Color32::WHITE),
    ));
    if ui
        .interact(
            Rect::from_center_size(avatar, Vec2::splat(44.)),
            ui.scope_id().with("workspace-menu"),
            Sense::click(),
        )
        .on_hover_text("Local workspace")
        .clicked()
    {
        app.feed.profile = true
    }
}

pub(super) fn navigation(ui: &mut Ui, app: &mut MotionApp) {
    let p = theme::palette();
    let r = ui.available_rect_before_wrap();
    ui.set_clip_rect(r.expand2(vec2(0., 20.)));
    let painter = ui.painter().clone();
    for i in 1..=14 {
        painter.rect_filled(
            Rect::from_min_max(pos2(r.left(), r.top() - i as f32), r.right_top()),
            0,
            Color32::from_black_alpha(2),
        );
    }
    painter.rect_filled(r, 0, p.panel);
    let pad = (r.width() * 0.022).min(11.);
    let col = (r.width() - 2. * pad) / 5.;
    // Slot two belongs to the create button.
    for (i, (dest, name, icon)) in [0, 1, 3, 4].into_iter().zip(LIBRARY_NAV) {
        let slot = Rect::from_min_size(
            pos2(r.left() + pad + i as f32 * col, r.top()),
            vec2(col, r.height()),
        );
        let dark = if p.panel == Color32::WHITE {
            Color32::BLACK
        } else {
            p.text
        };
        let id = ui.scope_id().with(("home-tab", name));
        let response = ui.interact(slot, id, Sense::click());
        let active = app.page == dest;
        let t = if app.feed.reduced {
            if active {
                1.
            } else {
                0.
            }
        } else {
            ui.ctx().animate_bool_with_time(id, active, 0.18)
        };
        let center = pos2(slot.center().x, r.top() + 24. - 2. * t);
        let bounds = Rect::from_center_size(center, Vec2::splat(23. + t));
        if active {
            match dest {
                ProjectPage::Home => {
                    painter.rect_filled(
                        Rect::from_center_size(center + vec2(0., 4.7), vec2(15., 8.)),
                        1,
                        dark,
                    );
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            center + vec2(-9., -1.),
                            center + vec2(0., -8.),
                            center + vec2(9., -1.),
                        ],
                        dark,
                        Stroke::NONE,
                    ));
                }
                ProjectPage::Projects => {
                    painter.rect_filled(bounds.shrink(4.), 2, dark);
                    painter.rect_stroke(
                        bounds.shrink(4.).translate(vec2(-3., -3.)),
                        2,
                        Stroke::new(1.2, dark),
                        egui::StrokeKind::Inside,
                    );
                    widgets::paint_icon(&painter, widgets::Icon::Play, bounds.shrink(7.), p.panel);
                }
                ProjectPage::Templates => {
                    painter.rect_filled(bounds.shrink(2.), 3, dark);
                    for (a, b) in [((-10., -4.), (10., -4.)), ((-4., -4.), (-4., 10.))] {
                        painter.line_segment(
                            [center + vec2(a.0, a.1), center + vec2(b.0, b.1)],
                            Stroke::new(1.3, p.panel),
                        );
                    }
                }
                _ => draw_mobile_nav_icon(&painter, icon, bounds, ink()),
            }
        } else {
            draw_mobile_nav_icon(&painter, icon, bounds, dark)
        }
        painter.text(
            pos2(center.x, r.top() + 51.),
            Align2::CENTER_CENTER,
            name,
            theme::font_medium((col / 5.85).clamp(8., 12.)),
            ink(),
        );
        if response.clicked() {
            if app.page != dest {
                app.search_text.clear();
                app.library.cancel();
                app.status.clear()
            }
            app.page = dest;
        }
    }
    let size = (col - 2.).clamp(39., 56.);
    let center = pos2(r.center().x, r.top() + 12.);
    let button = Rect::from_center_size(center, Vec2::splat(size));
    let response = ui
        .interact(button, ui.scope_id().with("home-new"), Sense::click())
        .on_hover_text("Create a project");
    let press =
        ui.ctx()
            .animate_bool_with_time(response.id, response.is_pointer_button_down_on(), 0.11);
    painter.circle_filled(
        center + vec2(0., 2.),
        size / 2. + 1.,
        Color32::from_black_alpha(15),
    );
    painter.circle_filled(center, size / 2. - press * 2., MINT);
    painter.text(
        center - vec2(0., 1.),
        Align2::CENTER_CENTER,
        "+",
        theme::font_regular(size * 0.61),
        Color32::BLACK,
    );
    if response.clicked() {
        app.create_dialog = true;
    }
}

fn clock(ui: &Ui, r: Rect, reduced: bool) -> f32 {
    if reduced || !ui.is_rect_visible(r) {
        return 0.;
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(32));
    (ui.input(|i| i.time) % 12.) as f32 * TAU / 6.
}

fn kinetic_title(ui: &mut Ui, reduced: bool) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, (w * 0.28).clamp(67., 120.)), Sense::hover());
    let t = clock(ui, r, reduced);
    let p = ui.painter_at(r);
    let c = r.center() - vec2(0., 4.);
    let scale = (w / 306.).min(1.47);
    let blue = if theme::palette().panel == Color32::WHITE {
        Color32::from_rgb(35, 74, 158)
    } else {
        Color32::from_rgb(133, 181, 255)
    };
    let font = theme::font_extrabold(36. * scale);
    let gap = 39. * scale;
    let axis = c - vec2(21. * scale, 0.);
    for (word, side) in [("Exo", -1.), ("Alight", 1.)] {
        let g = p.layout_no_wrap(word.into(), font.clone(), blue);
        let x = axis.x + gap * side - if side < 0. { g.size().x } else { 0. };
        // Horizontal bands bend the actual glyphs into a travelling ripple.
        let y = c.y - g.size().y * 0.5;
        let top = r.top().floor() as i32;
        for line in (top..r.bottom().ceil() as i32).step_by(2) {
            let yy = line as f32;
            let band = p.with_clip_rect(Rect::from_min_size(pos2(r.left(), yy), vec2(w, 2.)));
            let wave =
                (t * 2. + side + (yy - c.y) * 0.22).sin() * scale * (1. + (t * 2.).cos()) * 1.8;
            band.galley(pos2(x + wave, y), g.clone(), blue);
        }
    }
    for i in 0..5 {
        let radius = scale * (31. - 4.8 * i as f32);
        let f = i as f32 / 4.;
        let points = (0..=74)
            .map(|j| {
                let u = j as f32 / 74.;
                let a = TAU * (0.87 * u - 0.52 + 0.05 * f) + 0.37 * (t + f).sin();
                let ripple = (a * 4. + t * 2. + f).sin() * scale * 2.2;
                axis + Vec2::angled(a) * (radius + ripple)
            })
            .collect();
        p.add(egui::Shape::line(
            points,
            Stroke::new(
                scale * 2.8,
                Color32::from_rgb(
                    37 + (66. * f) as u8,
                    181 + (49. * f) as u8,
                    197 - (31. * f) as u8,
                ),
            ),
        ));
    }
}

fn pill(ui: &mut Ui, label: &str) -> bool {
    let p = theme::palette();
    let color = if p.panel == Color32::WHITE {
        Color32::from_gray(80)
    } else {
        p.text
    };
    let button = egui::Button::new(
        RichText::new(label)
            .font(theme::font_medium(if ui.available_width() < 230. {
                11.5
            } else {
                13.
            }))
            .color(color),
    )
    .stroke(Stroke::new(1., color))
    .fill(p.panel)
    .corner_radius(24.);
    ui.add_sized([ui.available_width(), 40.], button).clicked()
}

fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::palette().panel)
        .inner_margin(16)
        .corner_radius(9)
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(42),
        })
}

fn welcome(ui: &mut Ui, app: &mut MotionApp) {
    let p = theme::palette();
    let light = p.panel == Color32::WHITE;
    let text = if light {
        Color32::from_gray(107)
    } else {
        p.text_muted
    };
    card().show(ui,|ui|{
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y=0.;
        kinetic_title(ui,app.feed.reduced);
        ui.add_space(5.);
        let small=ui.available_width()<240.;
        ui.label(RichText::new("“Where do I start?”").font(theme::font_extrabold(if small{17.}else{20.})).color(if light{Color32::from_rgb(41,61,80)}else{p.text}));
        ui.add_space(9.);
        ui.label(RichText::new("Getting started  ·  8 steps").font(theme::font_regular(12.)).color(p.text_muted));
        for line in [
            "New to ExoAlight? Start here.",
            if small{"Animate a circle."}else{"Make a circle glide across the screen."},
            if small{"Press Play in the sample. Move a keyframe and play it again."}else{"Open the sample project and press Play. Then move the second keyframe to see how the timing changes."},
            if small{"Learn how to adjust easing and save your animation."}else{"Follow the tutorial to try a curved path, adjust the easing and save your first animation."},
        ]{
            ui.add_space(if small{11.}else{14.});
            ui.label(RichText::new(line).font(theme::font_regular(if small{14.}else{16.})).line_height(Some(if small{19.}else{22.})).color(text));
        }
        ui.add_space(18.);
        if pill(ui,"WATCH THE TUTORIAL"){app.feed.lesson=Some(0);}
        ui.add_space(10.);
        if pill(ui,"OPEN SAMPLE PROJECT"){sample(ui.ctx(),app,0);}
    });
}

fn preview(ui: &mut Ui, r: Rect, t: f32, variant: usize) {
    let p = ui.painter_at(r);
    let colors = [
        MINT,
        Color32::from_rgb(132, 166, 255),
        Color32::from_rgb(255, 161, 201),
        Color32::from_rgb(255, 198, 108),
    ];
    let color = colors[variant % 4];
    p.rect_filled(r, 8, Color32::from_rgb(18, 22, 43));
    let h = r.height();
    let c = r.center();
    let wave = |u: f32| {
        pos2(
            r.left() + r.width() * (0.14 + 0.72 * u),
            c.y + h * 0.22 * (u * TAU).cos(),
        )
    };
    for i in 0..=36 {
        p.circle_filled(wave(i as f32 / 36.), 1.25, color.gamma_multiply(0.5));
    }
    let u = 0.5 - 0.5 * t.cos();
    for i in (0..=5).rev() {
        let pos = wave((0.5 - 0.5 * (t - i as f32 * 0.10).cos()).clamp(0., 1.));
        p.circle_filled(
            pos,
            h * 0.112,
            color.gamma_multiply(if i == 0 { 1. } else { 0.24 - i as f32 * 0.035 }),
        );
    }
    p.circle_stroke(
        wave(u),
        h * 0.16,
        Stroke::new(1., color.gamma_multiply(0.58)),
    );
}
fn feature(ui: &mut Ui, app: &mut MotionApp) {
    let p = theme::palette();
    card().inner_margin(0).show(ui,|ui|{
        let (r,_)=ui.allocate_exact_size(vec2(ui.available_width(),134.),Sense::hover());
        preview(ui,r,clock(ui,r,app.feed.reduced),1);
        egui::Frame::new().inner_margin(16).show(ui,|ui|{
            ui.label(RichText::new("Make it move").font(theme::font_bold(20.)).color(ink()));
            ui.add_space(6.);
            ui.label(RichText::new("Try a different rhythm. Drag a handle in the curve editor to change how quickly your layer speeds up or slows down.").size(15.).color(p.text_muted));
            ui.add_space(12.);
            if pill(ui,"EXPLORE TUTORIALS"){app.page=ProjectPage::Tutorials;}
        });
    });
}
fn recent(ui: &mut Ui, ctx: &egui::Context, app: &mut MotionApp) {
    if draw_section_header(ui, "Explore Templates", true) {
        app.page = ProjectPage::Templates;
    }
    if let Some(i) = draw_template_circles(
        ui,
        is_home_mobile_layout(ctx.content_rect().width()),
        &app.search_text,
    ) {
        sample(ctx, app, i + 4);
    }
    ui.add_space(22.);
    if draw_section_header(ui, "Latest projects", true) {
        app.page = ProjectPage::Projects;
        app.library_section = LibrarySection::Projects;
    }
    draw_project_grid(ui, ctx, app, true, Some(3));
}

pub(super) fn feed(ui: &mut Ui, ctx: &egui::Context, app: &mut MotionApp) {
    let width = ui.available_width();
    if !app.search_text.is_empty() {
        recent(ui, ctx, app);
        return;
    }
    if width >= 620. {
        ui.add_space(24.);
        let left = (width * 0.49).min(500.);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 24.;
            ui.vertical(|ui| {
                ui.set_width(left);
                welcome(ui, app);
                ui.add_space(20.);
                feature(ui, app);
            });
            ui.vertical(|ui| {
                ui.set_width(width - left - 24.);
                recent(ui, ctx, app);
            });
        });
    } else {
        ui.add_space(10.);
        welcome(ui, app);
        ui.add_space(18.);
        feature(ui, app);
        ui.add_space(18.);
        recent(ui, ctx, app);
    }
}

pub(crate) const LESSONS:[(&str,&str);8]=[
 ("Start with a shape","Open the sample to try these steps. In a blank project, tap + and choose a circle from Shape."),
 ("Pick your layer","Tap the circle in the preview or select its colored strip on the timeline. Open Move & Transform."),
 ("Set the start","Move the playhead to the start. Drag the circle to the left. Tap the diamond to record its position."),
 ("Add a second key","Move the playhead one second ahead. Drag the circle toward the center and add a position keyframe."),
 ("Make an arc","Raise the middle position. At two seconds, add a final keyframe near the lower right."),
 ("Change the speed","Move two diamonds closer together to speed up that section. Move them apart to slow it down."),
 ("Smooth the motion","Select the segment and open the curve editor. Try Ease In Out to soften both ends."),
 ("Play and save","Press Play to review the motion. Use Save to keep a project file you can edit again."),
];

pub(super) fn overlays(ctx: &egui::Context, app: &mut MotionApp) {
    let p = theme::palette();
    if let Some(page) = app.feed.info {
        info(ctx, app, page);
        return;
    }
    if let Some(i) = app.feed.lesson {
        let mut open = false;
        let modal = egui::Modal::new(egui::Id::unique("guided-lesson"))
            .frame(card().inner_margin(20).corner_radius(15))
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 72.).clamp(150., 385.));
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 80.).max(100.))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{} of 8", i + 1))
                                .size(13.)
                                .color(p.text_muted),
                        );
                        let (r, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 102.), Sense::hover());
                        preview(ui, r, clock(ui, r, app.feed.reduced), i);
                        ui.add_space(10.);
                        ui.label(RichText::new(LESSONS[i].0).font(serif(22.)).color(ink()));
                        ui.label(
                            RichText::new(LESSONS[i].1)
                                .font(serif(16.))
                                .line_height(Some(23.))
                                .color(ink()),
                        );
                        ui.add_space(15.);
                        let next = if i == 7 {
                            "Open sample"
                        } else {
                            "Next step  →"
                        };
                        if ui
                            .add_sized(
                                [ui.available_width(), 46.],
                                egui::Button::new(
                                    RichText::new(next).size(15.).color(Color32::WHITE),
                                )
                                .corner_radius(23)
                                .fill(Color32::from_rgb(27, 63, 51)),
                            )
                            .clicked()
                        {
                            if i == 7 {
                                open = true
                            } else {
                                app.feed.lesson = Some(i + 1)
                            }
                        }
                        ui.horizontal_wrapped(|ui| {
                            if i > 0 && ui.button("Previous").clicked() {
                                app.feed.lesson = Some(i - 1)
                            }
                            if ui.button("Close").clicked() {
                                app.feed.lesson = None;
                            }
                            if i < 7 && ui.button("Open sample").clicked() {
                                open = true;
                            }
                        });
                    });
            });
        if modal.should_close() || open {
            app.feed.lesson = None
        }
        if open {
            sample(ctx, app, 0);
        }
    } else if app.feed.profile {
        let modal = egui::Modal::new(egui::Id::unique("workspace-profile"))
            .frame(card())
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 72.).clamp(155., 340.));
                ui.heading("Local workspace");
                ui.label(format!("{} saved projects", app.projects.len()));
                ui.add_space(10.);
                if pill(ui, "OPEN PROJECTS") {
                    app.page = ProjectPage::Projects;
                    app.library_section = LibrarySection::Projects;
                    app.feed.profile = false;
                }
                if pill(ui, "IMPORT ZIP") {
                    app.feed.profile = false;
                    app.open_project(ctx);
                }
                if pill(ui, "SETTINGS") {
                    app.feed.profile = false;
                    app.settings_open = true;
                }
                if ui.button("Close").clicked() {
                    app.feed.profile = false;
                }
            });
        if modal.should_close() {
            app.feed.profile = false
        }
    }
}

fn starter(index: usize) -> Project {
    use crate::state::{Layer, LayerKind, TransformKeyframe};
    let mut p = Project::new(
        "example",
        ["First motion", "Sky drift", "Rose orbit", "Golden hour"][index % 4],
        1280,
        720,
        exoalight_shared::project::FrameRate {
            numerator: 30,
            denominator: 1,
        },
    );
    p.duration_frames = 120;
    let color = [
        MINT,
        Color32::from_rgb(132, 166, 255),
        Color32::from_rgb(255, 161, 201),
        Color32::from_rgb(255, 198, 108),
    ][index % 4];
    let mut dot = Layer::new("Circle".into(), LayerKind::Shape, "Circle", color, 0., 4.);
    dot.scale = [0.115, 0.204];
    dot.position = [0.14, 0.72];
    for (t, x, y) in [
        (0., 0.14, 0.72),
        (1., 0.5, 0.28),
        (2., 0.86, 0.72),
        (3., 0.5, 0.28),
        (4., 0.14, 0.72),
    ] {
        dot.transform_keyframes.push(TransformKeyframe {
            channel: Default::default(),
            curve: None,
            time_sec: t,
            shape: dot.shape.clone(),
            position: [x, y],
            z: 0.,
            scale: dot.scale,
            rotation: 0.,
            skew_x: 0.,
            skew_y: 0.,
            aspect_lock: true,
        });
    }
    dot.transform_easing = state::BorderShadowEasing::EaseInOut;
    let mut bg = Layer::new(
        "Background".into(),
        LayerKind::Shape,
        "Rectangle",
        Color32::from_rgb(18, 22, 43),
        0.,
        4.,
    );
    bg.scale = [1., 1.];
    p.metadata.insert(
        "exoalign.editor.layers".into(),
        serde_json::json!([dot, bg]),
    );
    p
}
fn example(index: usize) -> Result<Project, String> {
    if index == 4 + PRESETS.len() {
        let mut project = crate::templates::magnetic()?;
        project
            .metadata
            .insert("exoalign.library.template".into(), true.into());
        return Ok(project);
    }
    let mut project = starter(index);
    if let Some(i) = index.checked_sub(4) {
        let key = PRESETS.get(i).ok_or("Unknown preset")?;
        project.title = TEMPLATES[i].0.into();
        project
            .metadata
            .insert("exoalign.library.template".into(), true.into());
        let mut state = EditorState::new(project, None);
        state.select_layer(Some(state.layers[0].id.clone()));
        if !inspector::add_catalog_effect(&mut state, key) {
            return Err(format!("Could not load {key}"));
        }
        state.sync_project()?;
        project = state.project;
    }
    Ok(project)
}
fn sample(ctx: &egui::Context, app: &mut MotionApp, index: usize) {
    let project = match example(index) {
        Ok(p) => p,
        Err(e) => {
            app.status = e;
            return;
        }
    };
    match crate::server::snapshot(|| crate::server::import_project(project)) {
        Ok(p) => app.install_project(ctx, p, Some(active_session_path()), "Opened sample project"),
        Err(e) => app.status = e,
    }
}

fn info(ctx: &egui::Context, app: &mut MotionApp, page: &str) {
    let p = theme::palette();
    let mut done = false;
    let modal=egui::Modal::new(egui::Id::unique("library-about")).frame(card()).show(ctx,|ui|{
        ui.set_width((ctx.content_rect().width()-58.).clamp(164.,416.));
        ui.horizontal(|ui|{
            ui.label(RichText::new(page).font(theme::font_semibold(16.)).color(ink()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{done=ui.button("Done").clicked();});
        });
        ui.add_space(12.);
        egui::ScrollArea::vertical().max_height((ctx.content_rect().height()-132.).max(100.)).show(ui,|ui|{
            if page=="About"{
                let (r,_)=ui.allocate_exact_size(vec2(ui.available_width(),125.),Sense::hover());
                let pen=ui.painter_at(r);
                pen.rect_filled(r,6,NAVY);
                pen.text(r.center()+vec2(23.,0.),Align2::CENTER_CENTER,"ExoAlight",theme::font_medium(20.),Color32::WHITE);
                widgets::paint_icon(&pen, widgets::Icon::Brand, Rect::from_center_size(r.center()-vec2(52.,0.),Vec2::splat(42.)),Color32::WHITE);
                ui.add_space(12.);
                ui.vertical_centered(|ui|{
                    ui.label(RichText::new("Made by Choru Official").font(theme::font_semibold(16.)).color(ink()));
                    ui.label(RichText::new("(Johnsteve Costaños)").font(theme::font_regular(14.)).color(ink()));
                    ui.add_space(6.);
                    ui.label("In collaboration with Exocore");
                    ui.label("Inspired by Alight Motion");
                });
                ui.add_space(10.);
                ui.separator();
                ui.label(format!("Version   {}",env!("CARGO_PKG_VERSION")));
                ui.label(format!("Platform   {} / {}",std::env::consts::OS,std::env::consts::ARCH));
                ui.label(format!("Library   {} projects",app.projects.len()));
            }
            let guide = crate::server::configured_port()
                .map(|port| format!("Open http://localhost:{port}/mcp/docs while ExoAlight is running."))
                .unwrap_or_else(|err| err.to_string());
            let items:&[(&str,&str)]=match page{
                "Privacy Settings"=>&[
                    ("Project storage","Projects and embedded images are saved on the computer running ExoAlight. Items in Trash stay there until restored."),
                    ("Local access","Connected MCP clients can open and edit projects, upload assets and download previews. Only share access with clients you trust."),
                    ("Analytics and profiling","This editor does not send usage or advertising profiles to third parties.")],
                "Open Source Libraries"=>&[
                    ("Interface","egui and eframe"),("Files and graphics","image, serde, serde_json, base64 and rfd"),("Fonts","Inter, Lora and JetBrains Mono. See the bundled SIL Open Font License files.")],
                "Get Support"=>&[
                    ("Select projects","Hold a project or choose Select. On a computer, use Ctrl or Cmd with a click. Select all includes only the projects shown by your search."),
                    ("Recover deleted projects","Open Projects, choose Trash, select the projects to keep and press Restore."),
                    ("Local MCP guide",guide.as_str())],
                _=>&[]
            };
            for (label,body) in items{
                egui::Frame::new().fill(p.surface).inner_margin(14).corner_radius(12).show(ui,|ui|{
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(*label).font(theme::font_semibold(15.)).color(ink()));
                    ui.add_space(5.);
                    ui.label(RichText::new(*body).size(14.).color(p.text_muted));
                });
                ui.add_space(8.);
            }
        });
    });
    if done || modal.should_close() {
        app.feed.info = None;
        app.settings_open = true;
    }
}

pub(super) const PRESETS: [&str; 6] = [
    "flip",
    "turbulentdisplace",
    "pyramid",
    "particles",
    "exposure",
    "boxblur",
];
pub(super) fn project_templates(ui: &mut Ui, app: &mut MotionApp) {
    if draw_section_header(ui, "Templates", true) {
        app.page = ProjectPage::Templates;
    }
    preset_cards(ui, app, true);
}

fn preset_cards(ui: &mut Ui, app: &mut MotionApp, compact: bool) {
    let ctx = ui.ctx().clone();
    let p = theme::palette();
    let all = !compact && app.feed.show_all;
    let q = app.search_text.trim().to_lowercase();
    let mut items = vec![];
    if "magnetic • illit music".contains(&q) {
        items.push((PRESETS.len(), "Magnetic • ILLIT", "MUSIC"));
    }
    for (i, (title, label)) in TEMPLATES.iter().enumerate() {
        if format!("{title} {label}").to_lowercase().contains(&q) {
            items.push((i, *title, *label));
        }
    }
    let width = ui.available_width();
    let n = if all {
        ((width + 10.) / 145.).floor().max(1.) as usize
    } else {
        usize::MAX
    };
    let w = if compact {
        let columns = ((width + 10.) / 126.)
            .floor()
            .clamp(2., TEMPLATES.len() as f32);
        ((width + 10.) / columns - 10.).min(196.)
    } else if all {
        (width + 10.) / n as f32 - 10.
    } else {
        (width * 0.48).clamp(160., 211.)
    };
    let image_height = if compact {
        (w * 0.49).clamp(50., 82.)
    } else {
        76.
    };
    let height = image_height + if compact { 30. } else { 71. };
    let draw = |ui: &mut Ui, app: &mut MotionApp| {
        for row in items.chunks(n) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                for &(i, title, label) in row {
                    let (r, response) = ui.allocate_exact_size(vec2(w, height), Sense::click());
                    let pen = ui.painter_at(r);
                    pen.rect_filled(r, 11, p.panel);
                    let image = Rect::from_min_size(r.min, vec2(w, image_height));
                    crate::gallery::tile(
                        ui,
                        image,
                        PRESETS.get(i).copied().unwrap_or("magnetic-illit"),
                        "",
                        false,
                    );
                    if !compact {
                        let tag = Rect::from_min_size(r.min + vec2(12., 86.), vec2(68., 18.));
                        pen.rect_filled(tag, 4, p.upload_bg);
                        pen.text(
                            tag.center(),
                            Align2::CENTER_CENTER,
                            label,
                            theme::font_semibold(10.),
                            p.upload_fg,
                        );
                    }
                    pen.text(
                        r.left_bottom() + vec2(10., if compact { -15. } else { -26. }),
                        Align2::LEFT_CENTER,
                        title,
                        theme::font_semibold(13.),
                        ink(),
                    );
                    if response.hovered() {
                        pen.rect_stroke(
                            r,
                            10,
                            Stroke::new(1.3, p.accent),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if response.on_hover_text("Open editable example").clicked() {
                        sample(&ctx, app, i + 4);
                    }
                }
            });
            ui.add_space(6.);
        }
    };
    if all {
        draw(ui, app)
    } else {
        egui::ScrollArea::horizontal()
            .id_salt(("template-presets", compact))
            .show(ui, |ui| draw(ui, app));
    }
}

pub(super) fn templates(ui: &mut Ui, app: &mut MotionApp) {
    let ctx = ui.ctx().clone();
    let p = theme::palette();
    ui.add_space(20.);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 86.), Sense::hover());
    let paint = ui.painter_at(r);
    paint.rect_filled(r, 13, p.panel);
    let icon = Rect::from_center_size(r.left_center() + vec2(30., 0.), Vec2::splat(25.));
    widgets::paint_icon(&paint, widgets::Icon::Media, icon, ink());
    paint.text(
        r.left_center() + vec2(50., 0.),
        Align2::LEFT_CENTER,
        "Project ZIP",
        theme::font_semibold(if r.width() < 300. { 12. } else { 15. }),
        ink(),
    );
    let btn = Rect::from_center_size(r.right_center() - vec2(51., 0.), vec2(76., 40.));
    if ui
        .place(
            btn,
            egui::Button::new(
                RichText::new("Upload")
                    .font(theme::font_medium(14.))
                    .color(p.upload_fg),
            )
            .fill(p.upload_bg)
            .corner_radius(12)
            .stroke(Stroke::NONE),
        )
        .clicked()
    {
        app.open_project(&ctx)
    }
    ui.add_space(18.);
    if draw_section_header(ui, "Discover Templates & Presets", true) {
        app.feed.show_all = !app.feed.show_all;
    }
    preset_cards(ui, app, false);
    ui.add_space(16.);
    ui.label(
        RichText::new("Your templates")
            .font(theme::font_semibold(18.))
            .color(ink()),
    );
    ui.add_space(8.);
    let templates: Vec<_> = app
        .filtered_projects()
        .into_iter()
        .filter(|p| p["template"] == true)
        .collect();
    if templates.is_empty() {
        ui.label(
            RichText::new("Open a preset above to add an editable copy here.")
                .size(13.)
                .color(p.text_muted),
        );
    }
    for project in templates {
        if let Some(action) = project_card(
            ui,
            &project,
            is_home_mobile_layout(ctx.content_rect().width()),
            false,
            false,
            false,
        ) {
            app.card_action(&ctx, action)
        }
        ui.add_space(6.);
    }
}

pub(super) fn tutorials(ui: &mut Ui, app: &mut MotionApp) {
    let p = theme::palette();
    ui.add_space(16.);
    let width = ui.available_width();
    let query = app.search_text.trim().to_lowercase();
    for (section, heading) in ["Tutorials", "Learn more"].into_iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(heading).font(serif(25.)).color(ink()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.link("User guide ›").clicked() {
                    app.feed.lesson = Some(0);
                }
            });
        });
        ui.add_space(12.);
        egui::ScrollArea::horizontal()
            .id_salt(("learn", section))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 18.;
                    let w = (width * 0.72).clamp(198., 278.);
                    for i in 0..3 {
                        let lesson = if section == 0 {
                            [0, 3, 6][i]
                        } else {
                            [1, 4, 7][i]
                        };
                        let (title, desc) = if section == 0 {
                            TUTORIALS[i]
                        } else {
                            LESSONS[lesson]
                        };
                        if !format!("{title} {desc}").to_lowercase().contains(&query) {
                            continue;
                        }
                        let (r, response) = ui.allocate_exact_size(vec2(w, 194.), Sense::click());
                        let pen = ui.painter_at(r);
                        pen.rect_filled(r, 10, p.panel);
                        let top = Rect::from_min_size(r.min, vec2(w, 112.));
                        let key = [
                            "starfield",
                            "cube",
                            "wavewarp",
                            "glitch",
                            "rgbsplit",
                            "hueshift",
                        ][i + section * 3];
                        crate::gallery::tile(ui, top, key, "", false);
                        pen.circle_filled(top.center(), 20., Color32::from_black_alpha(120));
                        widgets::paint_icon(
                            &pen,
                            widgets::Icon::Play,
                            Rect::from_center_size(top.center(), vec2(20., 20.)),
                            Color32::WHITE,
                        );
                        let label = truncate_project_title(ui, title, w - 20., serif(15.), ink());
                        pen.text(
                            r.min + vec2(10., 128.),
                            Align2::LEFT_CENTER,
                            label,
                            serif(15.),
                            ink(),
                        );
                        let body = pen.layout(
                            desc.into(),
                            theme::font_regular(11.5),
                            p.text_muted,
                            w - 20.,
                        );
                        pen.galley(r.min + vec2(10., 142.), body, p.text_muted);
                        if response.clicked() {
                            app.feed.lesson = Some(lesson);
                        }
                    }
                });
            });
        ui.add_space(20.);
        if section == 0 {
            let (columns, _, _) = started_grid_layout(width, false);
            let wide = columns == 2;
            ui.horizontal(|ui| {
                let gap = 10.;
                ui.spacing_mut().item_spacing.x = gap;
                for (i, name) in ["Getting Started", "Next Steps"].iter().enumerate() {
                    let (r, response) = ui.allocate_exact_size(
                        vec2((width - gap) * 0.5, if wide { 112. } else { 90. }),
                        Sense::click(),
                    );
                    let pen = ui.painter_at(r);
                    let bg = if i == 0 {
                        p.started_ice
                    } else {
                        p.started_lavender
                    };
                    let fg = if i == 0 {
                        p.started_ice_desc
                    } else {
                        p.started_lavender_desc
                    };
                    pen.rect_filled(r, 8, bg);
                    let t = clock(ui, r, app.feed.reduced) * 0.45;
                    for j in 0..16 {
                        let dir = Vec2::angled(j as f32 * TAU / 16. + t);
                        let corner = if i == 0 {
                            r.left_bottom()
                        } else {
                            r.right_top()
                        };
                        pen.line_segment(
                            [corner + dir * 18., corner + dir * 45.],
                            Stroke::new(2., p.started_arrow_bg.gamma_multiply(0.42)),
                        );
                    }
                    pen.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        *name,
                        theme::font_semibold(if width < 290. { 11. } else { 14. }),
                        fg,
                    );
                    if response.clicked() {
                        app.feed.lesson = Some(i * 4)
                    }
                }
            });
            ui.add_space(26.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{
        epaint::{ImageData, Primitive},
        Pos2,
    };
    use serde_json::json;
    fn fixture(page: ProjectPage) -> MotionApp {
        let mut app = MotionApp {
            page,
            projects_loaded: true,
            ..Default::default()
        };
        app.projects=["First motion","Late afternoon","Sky drift","Golden hour"].into_iter().enumerate().map(|(i,name)|
            json!({"id":format!("item-{i}"),"cover":crate::app::cover(&starter(i)),"title":name,"width":1280,"height":720,"bytes":4300,"duration_frames":120,"frame_rate":{"numerator":30,"denominator":1}})).collect();
        app
    }
    fn frame(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        events: Vec<egui::Event>,
        time: f64,
    ) -> egui::FullOutput {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                events,
                time: Some(time),
                ..Default::default()
            },
            |ui| app.home_ui(ui, ctx),
        )
    }
    #[test]
    fn templates_above_projects_across_layouts() {
        for size in [
            vec2(258., 574.),
            vec2(360., 716.),
            vec2(768., 1024.),
            vec2(1280., 800.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = fixture(ProjectPage::Projects);
            for n in 0..3 {
                frame(&ctx, &mut app, size, vec![], n as f64 * 0.2).drop_without_applying_deltas();
            }
            let out = frame(&ctx, &mut app, size, vec![], 0.8);
            let top = |label: &str| {
                out.shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t)
                            if t.galley.text() == label
                                && t.pos.x > if size.x >= 1200. { 244. } else { 0. } =>
                        {
                            Some(t.pos.y)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {label} at {size:?}"))
            };
            assert!(top("Templates") < top("Card flip"));
            assert!(top("Card flip") < top("Your projects"));
            assert!(top("Your projects") < top("First motion"));
            assert!(top("First motion") < size.y - 72.);
            out.drop_without_applying_deltas();
        }
    }

    fn tap_label(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        time: &mut f64,
        label: &str,
    ) {
        *time += 0.35;
        for _ in 0..2 {
            frame(ctx, app, size, vec![], *time).drop_without_applying_deltas();
        }
        let out = frame(ctx, app, size, vec![], *time);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| {
                panic!("{label} not found at {size:?} in {:?}", app.library_section)
            });
        assert!(
            Rect::from_min_size(Pos2::ZERO, size).contains(pos),
            "{label} {pos:?} at {size:?}"
        );
        out.drop_without_applying_deltas();
        for pressed in [true, false] {
            *time += 0.03;
            frame(
                ctx,
                app,
                size,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
                *time,
            )
            .drop_without_applying_deltas();
        }
    }

    #[test]
    fn delete_all_confirm_and_restore_same_title_projects() {
        crate::server::with_temporary_library(|| {
            use crate::server::{create_project, list_projects};
            // The empty startup session must never be selected or trashed.
            assert_eq!(list_projects().unwrap()["projects"], json!([]));
            let mut created = std::collections::BTreeSet::new();
            for _ in 0..18 {
                let project = create_project(
                    &json!({"title":"Untitled Project","width":1920,"height":1080,"fps":30}),
                )
                .unwrap();
                assert!(created.insert(project.id));
            }
            let ids = |rows: &[serde_json::Value]| {
                rows.iter()
                    .map(|r| r["id"].as_str().unwrap().to_owned())
                    .collect::<std::collections::BTreeSet<_>>()
            };
            for size in [vec2(258., 574.), vec2(768., 1024.), vec2(1552., 797.)] {
                let ctx = egui::Context::default();
                theme::apply(&ctx);
                let mut app = fixture(ProjectPage::Projects);
                app.apply_library(list_projects().unwrap());
                let original = ids(&app.projects);
                assert_eq!(original, created);
                let mut time = 0.;
                let mut tap =
                    |app: &mut MotionApp, label: &str| tap_label(&ctx, app, size, &mut time, label);
                tap(&mut app, "Select");
                tap(&mut app, "Select all");
                assert_eq!(app.library.selected, original);
                tap(&mut app, "Delete all");
                assert_eq!(app.library.confirming_count(), Some(18));
                assert_eq!(app.projects.len(), 18);
                tap(&mut app, "Move to Trash");
                assert!(
                    app.projects.is_empty(),
                    "size {size:?} notice {}",
                    app.library.notice
                );
                assert_eq!(ids(&app.library.trash), original);
                app.apply_library(list_projects().unwrap());
                assert!(app.projects.is_empty());
                tap(&mut app, "View Trash");
                assert_eq!(
                    app.library_section,
                    LibrarySection::Trash,
                    "After View Trash, notice {:?}",
                    app.library.notice
                );
                assert!(!app.library.selecting);
                tap(&mut app, "Select");
                tap(&mut app, "Select all");
                tap(&mut app, "Restore");
                app.apply_library(list_projects().unwrap());
                assert!(app.library.trash.is_empty());
                assert_eq!(ids(&app.projects), original);
            }
        });
    }

    #[test]
    fn home_selection_and_cancel() {
        for size in [
            vec2(258., 574.),
            vec2(360., 716.),
            vec2(768., 1024.),
            vec2(1280., 800.),
        ] {
            let ctx = egui::Context::default();
            theme::apply_light(&ctx);
            let mut app = fixture(ProjectPage::Projects);
            let mut time = 0.;
            let mut tap =
                |app: &mut MotionApp, label: &str| tap_label(&ctx, app, size, &mut time, label);
            tap(&mut app, "Select");
            assert!(app.library.selecting, "{size:?}");
            tap(&mut app, "First motion");
            tap(&mut app, "Golden hour");
            assert_eq!(app.library.selected.len(), 2, "{size:?}");
            tap(&mut app, "Select all");
            assert_eq!(app.library.selected.len(), 4);
            app.search_text = "Golden".into();
            tap(&mut app, "Delete");
            assert_eq!(app.library.selected.len(), 1);
            assert_eq!(app.library.confirming_count(), Some(1));
            frame(&ctx, &mut app, size, vec![], time + 0.06).drop_without_applying_deltas();
            // Escape on a confirmation must not edit the library.
            frame(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                time + 0.1,
            )
            .drop_without_applying_deltas();
            assert_eq!(app.projects.len(), 4);
            assert_eq!(app.library.confirming_count(), None);
        }
    }
    #[test]
    fn magnetic_template_includes_editable_layers_audio_and_markers() {
        let p = example(4 + PRESETS.len()).unwrap();
        assert!(p
            .tracks
            .iter()
            .any(|t| t.kind == exoalight_shared::project::TrackKind::Audio));
        let mut s = EditorState::new(p, None);
        assert!(s.layers.len() > 5 && s.markers.len() > 10);
        s.sync_project().unwrap();
    }

    #[test]
    fn templates_reopen_with_effects() {
        for i in 0..PRESETS.len() {
            let project = example(i + 4).unwrap();
            assert_eq!(project.metadata["exoalign.library.template"], true);
            let s = EditorState::new(project, None);
            assert_eq!(s.layers[0].effects.len(), 1);
        }
    }
    #[test]
    fn sample_moves_and_reopens() {
        let mut s = EditorState::new(starter(0), None);
        let x = s.layers[0].position[0];
        s.seek(2.);
        assert!(s.layers[0].position[0] > x + 0.5);
        s.sync_project().unwrap();
        assert_eq!(
            EditorState::new(s.project, None).layers[0]
                .transform_keyframes
                .len(),
            5
        );
    }

    #[test]
    #[ignore = "write rendered Home screens to the review directory"]
    fn render_home() {
        let folder = "../target/home-check";
        std::fs::create_dir_all(folder).unwrap();
        for (w, h) in [
            (258, 574),
            (360, 716),
            (768, 1024),
            (1024, 768),
            (1280, 800),
        ] {
            for name in [
                "home",
                "projects",
                "selection",
                "tutorials",
                "templates",
                "drawer",
                "updates",
                "about",
                "lesson",
                "motion",
                "dark",
            ] {
                if std::env::var_os("EXOALIGHT_SETTINGS_CAPTURE").is_some()
                    && !matches!(name, "drawer" | "updates" | "about")
                {
                    continue;
                }
                if w != 360
                    && !matches!(name, "home" | "projects" | "selection" | "updates")
                    && !(w == 768 && matches!(name, "templates" | "tutorials"))
                {
                    continue;
                }
                let page = match name {
                    "projects" | "selection" => ProjectPage::Projects,
                    "tutorials" => ProjectPage::Tutorials,
                    "templates" => ProjectPage::Templates,
                    _ => ProjectPage::Home,
                };
                let size = vec2(w as f32, h as f32);
                let ctx = egui::Context::default();
                if matches!(name, "dark" | "updates" | "about") || (name == "projects" && w != 360)
                {
                    theme::apply(&ctx)
                } else {
                    theme::apply_light(&ctx)
                }
                let mut app = fixture(page);
                if name == "selection" {
                    app.library.toggle("item-0".into());
                    app.library.toggle("item-2".into())
                }
                if matches!(name, "drawer" | "updates") {
                    app.settings_open = true;
                    app.connections.update_status = "You’re up to date".into();
                }
                if name == "about" {
                    app.feed.info = Some("About");
                }
                if name == "lesson" {
                    app.feed.lesson = Some(0)
                }
                let mut textures =
                    std::collections::HashMap::<egui::TextureId, egui::ColorImage>::new();
                for n in 0..5 {
                    let out = frame(
                        &ctx,
                        &mut app,
                        size,
                        vec![],
                        n as f64 * 0.13 + if name == "motion" { 1. } else { 0. },
                    );
                    for (id, deltas) in &out.textures_delta.set {
                        for delta in deltas {
                            let ImageData::Color(src) = &delta.image;
                            if let Some([x, y]) = delta.pos {
                                let dst = textures.get_mut(id).unwrap();
                                for j in 0..src.height() {
                                    for i in 0..src.width() {
                                        dst[(x + i, y + j)] = src[(i, j)];
                                    }
                                }
                            } else {
                                textures.insert(*id, src.as_ref().clone());
                            }
                        }
                    }
                    if n == 4 {
                        let mut img = image::RgbaImage::new(w, h);
                        for prim in ctx.tessellate(out.shapes.clone(), out.pixels_per_point) {
                            let Primitive::Mesh(m) = prim.primitive else {
                                continue;
                            };
                            let tex = &textures[&m.texture_id];
                            for tri in m.indices.chunks_exact(3) {
                                let v = [0, 1, 2].map(|i| m.vertices[tri[i] as usize]);
                                crate::export::raster(
                                    &mut img,
                                    tex,
                                    prim.clip_rect
                                        .intersect(Rect::from_min_size(Pos2::ZERO, size)),
                                    v,
                                );
                            }
                        }
                        img.save(format!("{folder}/{name}-{w}.png")).unwrap();
                    }
                    out.drop_without_applying_deltas();
                }
            }
        }
    }
}
