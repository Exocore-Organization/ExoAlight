//! Project creation, canvas settings and the export sheet share the same
//! resolution rules. The form is a draft, separate from the open editor.
use super::*;
use crate::export::Format;
use crate::media::{Asset, Picker};
use crate::state::{background, Layer, BACKGROUND_METADATA_KEY};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke, Ui};
use exoalight_shared::project::{Effect, FrameRate, Keyframe};

#[cfg(test)]
mod tests;

const NAVY: Color32 = Color32::from_rgb(30, 33, 58);
const PANEL: Color32 = Color32::from_rgb(51, 55, 80);
const PAPER: Color32 = Color32::from_rgb(236, 238, 239);
const WHITE: Color32 = Color32::WHITE;
const MINT: Color32 = Color32::from_rgb(0, 250, 182);
const MUTED: Color32 = Color32::from_rgb(98, 103, 125);
const LIGHT_GREY: [u8; 4] = [215, 215, 215, 255];
const COLORS: [(&str, [u8; 4]); 6] = [
    ("Transparent", [0; 4]),
    ("Black", [0, 0, 0, 255]),
    ("Dark Grey", [64, 64, 64, 255]),
    ("Grey", [128, 128, 128, 255]),
    ("Light Grey", LIGHT_GREY),
    ("White", [255; 4]),
];
const SIZES: [u32; 8] = [2160, 1440, 1080, 720, 540, 480, 360, 270];
const RATES: [u32; 12] = [12, 15, 18, 20, 24, 25, 30, 48, 50, 60, 90, 120];
const RATIOS: [(u32, u32); 5] = [(16, 9), (9, 16), (4, 5), (1, 1), (4, 3)];
const EDIT_TIME: &str = "exoalign.edit_ms";

fn resolution(v: u32) -> String {
    match v {
        2160 => "2160p (4K)",
        1440 => "1440p (QHD)",
        1080 => "1080p (FHD)",
        720 => "720p (HD)",
        540 => "540p (SD)",
        _ => return format!("{v}p"),
    }
    .into()
}

fn dimensions((w, h): (u32, u32), pixels: u32) -> [u32; 2] {
    let base = w.min(h).max(1);
    [w, h].map(|v| {
        ((u64::from(v) * u64::from(pixels) + u64::from(base / 2)) / u64::from(base))
            .min(u64::from(u32::MAX)) as u32
    })
}

fn match_ratio([w, h]: [u32; 2]) -> Option<usize> {
    RATIOS
        .iter()
        .position(|&(x, y)| dimensions((x, y), w.min(h)) == [w, h])
}

#[derive(Clone, Copy, PartialEq)]
enum Sizing {
    Ratio(usize),
    Custom,
    Auto,
}

struct Form {
    size: [u32; 2],
    fps: FrameRate,
    color: [u8; 4],
    sizing: Sizing,
    picker: Picker,
    media: Option<Asset>,
    include: bool,
    error: String,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            size: [1080, 1920],
            fps: FrameRate {
                numerator: 30,
                denominator: 1,
            },
            color: LIGHT_GREY,
            sizing: Sizing::Ratio(1),
            picker: Picker::default(),
            media: None,
            include: true,
            error: String::new(),
        }
    }
}

impl Form {
    fn for_editor(state: &EditorState) -> Self {
        let p = &state.project;
        let size = [p.width, p.height];
        let sizing = if p
            .metadata
            .get("exoalign.auto_size")
            .is_some_and(|v| *v == true)
        {
            Sizing::Auto
        } else {
            match_ratio(size).map_or(Sizing::Custom, Sizing::Ratio)
        };
        Self {
            size,
            fps: p.frame_rate,
            color: background(p).unwrap_or([0; 4]),
            sizing,
            ..Default::default()
        }
    }

    fn valid(&self) -> bool {
        self.size.iter().all(|n| (1..=8192).contains(n)) && !self.picker.busy()
    }

    fn load(&mut self, create: bool) {
        let Some(result) = self.picker.poll() else {
            return;
        };
        let asset = match result {
            Ok(a) => a,
            Err(e) => {
                self.error = e;
                return;
            }
        };
        self.choose(asset, create);
    }

    fn choose(&mut self, asset: Asset, create: bool) {
        if !(1..=8192).contains(&asset.width) || !(1..=8192).contains(&asset.height) {
            self.error = format!(
                "{} × {} exceeds the 8192 px canvas limit",
                asset.width, asset.height
            );
            return;
        }
        self.size = [asset.width, asset.height];
        self.sizing = Sizing::Auto;
        if create {
            if let Some(fps) = asset.fps.filter(|fps| fps.is_finite() && *fps > 0.) {
                self.fps = FrameRate {
                    numerator: fps.round().clamp(1., 240.) as u32,
                    denominator: 1,
                };
            }
            self.media = Some(asset);
            self.include = true;
        }
        self.error.clear();
    }

    fn apply(&self, state: &mut EditorState) -> Result<(), String> {
        let old = state.project.frame_rate;
        let change_rate = old != self.fps;
        if change_rate {
            // Editor transforms use seconds. Native effects and clip keys use
            // frame numbers, so preserve their times when the FPS changes.
            let factor = f64::from(self.fps.numerator) * f64::from(old.denominator)
                / (f64::from(self.fps.denominator) * f64::from(old.numerator));
            let scale = |frame: u64| (frame as f64 * factor).round() as u64;
            let mut snapshot = state.snapshot();
            fn keys(ks: &mut [Keyframe], scale: impl Fn(u64) -> u64 + Copy) -> Result<(), String> {
                let mut frames = std::collections::HashSet::new();
                for k in ks {
                    k.frame = scale(k.frame);
                    if !frames.insert(k.frame) {
                        return Err(
                            "This frame rate would merge keyframes. Choose a higher rate.".into(),
                        );
                    }
                }
                Ok(())
            }
            fn effects(
                items: &mut [Effect],
                scale: impl Fn(u64) -> u64 + Copy,
            ) -> Result<(), String> {
                for e in items {
                    for ks in e.keyframes.values_mut() {
                        keys(ks, scale)?
                    }
                }
                Ok(())
            }
            fn layers(
                items: &mut [Layer],
                scale: impl Fn(u64) -> u64 + Copy,
            ) -> Result<(), String> {
                for l in items {
                    effects(&mut l.effects, scale)?;
                    layers(&mut l.children, scale)?;
                }
                Ok(())
            }
            layers(&mut snapshot.layers, scale)?;
            for preset in &mut snapshot.layer_presets {
                layers(&mut preset.layers, scale)?
            }
            for t in &mut snapshot.tracks {
                for c in &mut t.clips {
                    let end = scale(c.start_frame.saturating_add(c.duration_frames));
                    c.start_frame = scale(c.start_frame);
                    c.duration_frames = end.saturating_sub(c.start_frame).max(1);
                    effects(&mut c.effects, scale)?;
                    for ks in c.keyframes.values_mut() {
                        keys(ks, scale)?
                    }
                }
            }
            state.record_history();
            state.layers = snapshot.layers;
            state.layer_presets = snapshot.layer_presets;
            state.project.tracks = snapshot.tracks;
            state.project.frame_rate = self.fps;
            state.project.duration_frames = scale(state.project.duration_frames).max(1);
        } else {
            state.record_history();
        }
        [state.project.width, state.project.height] = self.size;
        state.project.metadata.insert(
            BACKGROUND_METADATA_KEY.into(),
            serde_json::json!(self.color),
        );
        state.project.metadata.insert(
            "exoalign.auto_size".into(),
            (self.sizing == Sizing::Auto).into(),
        );
        state.dirty = true;
        state.seek(state.playhead_sec);
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Composition {
    new: Option<New>,
    settings: Option<Form>,
    share: Option<Share>,
    elapsed_ms: f64,
}

struct New {
    element: bool,
    title: String,
    default_title: String,
    draft: Form,
}

struct Share {
    format: Format,
    pixels: Option<u32>,
}

pub(super) enum Action {
    Save,
    Session,
    Export(Format, u32, u32),
}

impl Composition {
    pub(super) fn installed(&mut self, p: &Project) {
        *self = Self {
            elapsed_ms: p
                .metadata
                .get(EDIT_TIME)
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as f64,
            ..Default::default()
        };
    }
    pub(super) fn editing(&self) -> bool {
        self.settings.is_some()
            || self.share.is_some()
            || self.new.as_ref().is_some_and(|n| n.draft.picker.busy())
    }
    pub(super) fn tick(&mut self, state: &mut EditorState, dt: f32) {
        self.elapsed_ms += 1000. * f64::from(dt.clamp(0., 2.));
        // Store the counter only when an edit was already due to be saved.
        if state.dirty {
            state
                .project
                .metadata
                .insert(EDIT_TIME.into(), (self.elapsed_ms as u64).into());
        }
    }

    pub(super) fn buttons(&mut self, ui: &mut Ui, state: &mut EditorState) {
        if widgets::icon_button(ui, widgets::Icon::Export, false, "Export & Share").clicked() {
            state.playing = false;
            state.camera_hint_until = Some(0.);
            self.share = Some(Share {
                format: Format::Mp4,
                pixels: None,
            });
        }
        if widgets::icon_button(ui, widgets::Icon::Settings, false, "Project settings").clicked() {
            state.playing = false;
            state.camera_hint_until = Some(0.);
            self.settings = Some(Form::for_editor(state));
        }
    }
    pub(super) fn overlays(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        status: &str,
        space: Option<u64>,
    ) -> Option<Action> {
        if let Some(form) = &mut self.settings {
            let (close, action) = settings(ctx, form, state, status, self.elapsed_ms as u64);
            if close {
                self.settings = None
            }
            return action;
        }
        if let Some(share) = &mut self.share {
            let (close, action) = share.show(ctx, state, space);
            if close {
                self.share = None
            }
            return action;
        }
        None
    }
}

fn next_name(projects: &[serde_json::Value], element: bool) -> String {
    if element {
        return "New Element".into();
    }
    let names: std::collections::HashSet<_> = projects
        .iter()
        .filter_map(|p| p["title"].as_str())
        .collect();
    let mut n = 1;
    while names.contains(format!("New Project {n}").as_str()) {
        n += 1
    }
    format!("New Project {n}")
}

enum Document {
    Blank(serde_json::Value),
    WithMedia(Project),
}

impl New {
    fn document(&self, ctx: &egui::Context) -> Result<Document, String> {
        let f = &self.draft;
        let [width, height] = f.size;
        let title = self.title.trim();
        if title.is_empty() {
            return Err("Enter a project name.".into());
        }
        if !f.valid() {
            return Err("Choose a valid canvas size.".into());
        }
        let color = if self.element { [0; 4] } else { f.color };
        let Some(asset) = f.media.as_ref().filter(|_| f.include) else {
            if f.sizing != Sizing::Auto && (width < 64 || height < 64) {
                return Err("Use at least 64 px per side for a blank project.".into());
            }
            return Ok(Document::Blank(serde_json::json!({
                "title":title, "draft":true,"element":self.element,
                "width":width,"height":height, "fps":f.fps.numerator,
                "background":color,"auto_size":f.sizing==Sizing::Auto
            })));
        };
        let mut p = Project::new("initial", title, width, height, f.fps);
        p.duration_frames = asset
            .duration_ms
            .map_or(16 * u64::from(f.fps.numerator), |ms| {
                (ms.saturating_mul(u64::from(f.fps.numerator))
                    .saturating_add(500)
                    / 1000)
                    .max(1)
            });
        p.metadata
            .insert(BACKGROUND_METADATA_KEY.into(), serde_json::json!(color));
        p.metadata.insert(
            "exoalign.auto_size".into(),
            (f.sizing == Sizing::Auto).into(),
        );
        if self.element {
            p.metadata
                .insert("exoalign.library.element".into(), true.into());
        }
        let mut s = EditorState::new(p, None);
        asset.insert(ctx, &mut s)?;
        s.sync_project()?;
        s.project
            .validate()
            .map_err(|e| format!("Invalid initial project: {e:?}"))?;
        Ok(Document::WithMedia(s.project))
    }
}

fn start(ctx: &egui::Context, app: &mut MotionApp, doc: Document) {
    match crate::server::snapshot(|| match doc {
        Document::Blank(args) => crate::server::create_project(&args),
        Document::WithMedia(project) => crate::server::import_project(project),
    }) {
        Ok(p) => app.install_project(ctx, p, Some(active_session_path()), "Project created"),
        Err(e) => {
            if let Some(new) = &mut app.composition.new {
                new.draft.error = e;
            }
        }
    }
}

fn surface(
    ctx: &egui::Context,
    id: &'static str,
    color: Color32,
    full: bool,
    draw: impl FnOnce(&mut Ui),
) -> bool {
    sheet(ctx, id, color, full, |ui, max_h| {
        scroll_body(ui, max_h, draw)
    })
}

fn scroll_body(ui: &mut Ui, height: f32, draw: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    egui::ScrollArea::vertical()
        .min_scrolled_height(0.)
        .max_height(height.max(0.))
        .auto_shrink([false, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.set_width(width);
            draw(ui);
        });
}

fn sheet(
    ctx: &egui::Context,
    id: &'static str,
    color: Color32,
    full: bool,
    draw: impl FnOnce(&mut Ui, f32),
) -> bool {
    let screen = ctx.content_rect().size();
    let small = is_home_mobile_layout(screen.x);
    let width = if small { screen.x } else { 484. };
    let id = egui::Id::unique(id);
    let mut area = egui::Modal::default_area(id).default_size(vec2(width, screen.y));
    if small {
        area = area.anchor(Align2::CENTER_BOTTOM, Vec2::ZERO);
    }
    let round = if full && small { 0 } else { 20 };
    let bottom = if small { 0 } else { round };
    let radius = egui::CornerRadius {
        ne: round,
        nw: round,
        sw: bottom,
        se: bottom,
    };
    let max_h = if small {
        screen.y
    } else {
        (screen.y - 28.).max(100.)
    };
    let shown = egui::Modal::new(id)
        .area(area)
        .backdrop_color(Color32::from_black_alpha(if color == PANEL {
            85
        } else {
            166
        }))
        .frame(egui::Frame::NONE.corner_radius(radius).fill(color))
        .show(ctx, |ui| {
            ui.set_width(width);
            // A scroll area adopts the parent area's default 400 px height
            // unless it is explicitly offered the real viewport height.
            ui.set_max_height(max_h);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            draw(ui, max_h);
        });
    shown.should_close()
}

fn row(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover())
        .0
}
fn inset(r: Rect) -> Rect {
    r.shrink2(vec2((r.width() / 12.).min(34.), 0.))
}

fn label(ui: &Ui, r: Rect, align: Align2, text: impl ToString, size: f32, color: Color32) {
    let anchor = align.pos_in_rect(&r);
    ui.painter_at(r).text(
        anchor,
        align,
        text.to_string(),
        theme::font_regular(size),
        color,
    );
}

fn glyph(ui: &mut Ui, r: Rect, id: &'static str, icon: widgets::Icon, ink: Color32) -> bool {
    let response = ui.interact(r, ui.make_persistent_id(id), Sense::click());
    let c = if response.hovered() { MINT } else { ink };
    widgets::paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(r.center(), Vec2::splat(21.)),
        c,
    );
    response.on_hover_text(id).clicked()
}

// A fixed edit slot prevents the clear control from moving the right-side
// settings/export buttons when the software keyboard appears.
fn field(
    ui: &mut Ui,
    r: Rect,
    id: &'static str,
    text: &mut String,
    color: Color32,
    always_clear: bool,
) -> bool {
    let text_id = ui.make_persistent_id(id);
    let focus = ui.memory(|m| m.has_focus(text_id));
    let mut edit = r;
    let clear = r.width() >= 50. && !text.is_empty() && (always_clear || focus);
    if clear {
        edit.max.x -= 27.;
    }
    // The caller already allocated the whole slot. A scope_builder here would
    // advance the parent cursor to the shorter edit rect when Clear appears.
    let response = {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(edit)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child.visuals_mut().selection.stroke.color = MINT;
        child.visuals_mut().text_cursor.stroke.color = MINT;
        child.set_clip_rect(child.clip_rect().intersect(edit.expand(1.)));
        child.add_sized(
            edit.size(),
            egui::TextEdit::singleline(text)
                .id(text_id)
                .char_limit(180)
                .desired_width(edit.width())
                .align(egui::Align2::LEFT_CENTER)
                .font(theme::font_regular(if r.width() < 145. {
                    12.5
                } else {
                    14.5
                }))
                .hint_text(egui::RichText::new("Project name").color(MUTED))
                .text_color(color)
                .margin(egui::Margin::ZERO)
                .frame(egui::Frame::NONE),
        )
    };
    let mut active = response.has_focus();
    if clear {
        let button =
            Rect::from_center_size(r.right_center() - Vec2::X * 12., vec2(26., r.height()));
        let hit = ui.interact(button, text_id.with("clear"), Sense::click());
        let ink = if hit.hovered() {
            MINT
        } else {
            color.gamma_multiply(0.75)
        };
        ui.painter()
            .circle_stroke(button.center(), 7.4, Stroke::new(1., ink));
        widgets::paint_icon(
            ui.painter(),
            widgets::Icon::Close,
            Rect::from_center_size(button.center(), Vec2::splat(10.)),
            ink,
        );
        if hit.on_hover_text("Clear name").clicked() {
            text.clear();
            response.request_focus();
            active = true;
        }
    }
    let line = if active {
        Stroke::new(1.75, MINT)
    } else {
        Stroke::new(1., color.gamma_multiply(0.43))
    };
    ui.painter().hline(r.x_range(), r.bottom() - 2., line);
    active
}

pub(super) fn title(
    ui: &mut Ui,
    width: f32,
    name: &mut String,
    state: &mut EditorState,
    remote: Option<&remote::Client>,
) {
    let slot = ui.allocate_exact_size(vec2(width, 36.), Sense::hover()).0;
    let mut edit = slot.shrink2(vec2(2., 1.));
    if let Some(remote) = remote.filter(|c| c.active()) {
        edit.max.y -= 13.;
        remote.badge(
            ui,
            Rect::from_min_size(edit.left_bottom(), vec2(width.min(132.), 15.)),
            true,
        );
    }
    let live = field(
        ui,
        edit,
        "project-title",
        name,
        theme::palette().text,
        false,
    );
    if !live {
        if name.trim().is_empty() {
            name.clone_from(&state.project.title);
        } else if name.trim() != name.as_str() {
            *name = name.trim().to_owned();
        }
    }
    if !name.trim().is_empty() && state.project.title != name.trim() {
        state.project.title = name.trim().into();
        state.dirty = true;
    }
}

fn selector(ui: &mut Ui, form: &mut Form, ink: Color32) {
    let slot = inset(row(ui, 64.));
    let k = (slot.width() / 280.).min(1.18);
    let gap = (slot.width() - 207. * k) / 5.;
    let mut left = slot.left();
    for (i, (w, h)) in [
        (52., 29.),
        (29., 52.),
        (29., 36.),
        (29., 29.),
        (39., 29.),
        (29., 29.),
    ]
    .into_iter()
    .enumerate()
    {
        let c = pos2(left + w * k * 0.5, slot.center().y);
        let r = Rect::from_center_size(c, vec2(w * k, h * k));
        let button = Rect::from_center_size(c, vec2((w * k + gap * 0.7).max(24.), slot.height()));
        let response = ui.interact(button, ui.make_persistent_id(("ratio", i)), Sense::click());
        let active = if i == 5 {
            form.sizing == Sizing::Custom
        } else {
            form.sizing == Sizing::Ratio(i)
        };
        let fill = if active {
            MINT
        } else if response.hovered() {
            Color32::from_rgb(207, 255, 238)
        } else {
            WHITE
        };
        ui.painter().rect_filled(r, 3., fill);
        if active {
            ui.painter()
                .rect_stroke(r, 3., Stroke::new(1.25, NAVY), egui::StrokeKind::Inside);
        } else if ink != WHITE {
            for (dx, dy) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
                let p = c + r.size() * vec2(dx, dy) * 0.5;
                let line = Stroke::new(1., PANEL);
                ui.painter().line_segment([p, p - Vec2::X * dx * 4.], line);
                ui.painter().line_segment([p, p - Vec2::Y * dy * 4.], line);
            }
        }
        if let Some(&(x, y)) = RATIOS.get(i) {
            label(
                ui,
                r,
                Align2::CENTER_CENTER,
                format!("{x}:{y}"),
                (10.4 * k).max(9.),
                NAVY,
            );
            if response.clicked() {
                let short = form.size[0].min(form.size[1]);
                let v = if SIZES.contains(&short) { short } else { 1080 };
                form.sizing = Sizing::Ratio(i);
                form.size = dimensions((x, y), v);
                form.error.clear();
            }
        } else {
            widgets::paint_icon(ui.painter(), widgets::Icon::Pencil, r.shrink(5. * k), MUTED);
            if response.on_hover_text("Custom dimensions").clicked() {
                form.sizing = Sizing::Custom;
                form.error.clear();
            }
        }
        left += w * k + gap;
    }
}

fn swatch(ui: &Ui, r: Rect, rgba: [u8; 4]) -> f32 {
    let c = r.left_center() + Vec2::X * 22.;
    let square = Rect::from_center_size(c, Vec2::splat(21.));
    if rgba[3] == 0 {
        for y in 0..4 {
            for x in 0..4 {
                let col = if (x + y) % 2 == 0 {
                    Color32::from_gray(178)
                } else {
                    Color32::from_gray(240)
                };
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        square.min + vec2(x as f32, y as f32) * 5.25,
                        Vec2::splat(5.25),
                    ),
                    0.,
                    col,
                );
            }
        }
    } else {
        let [r, g, b, a] = rgba;
        ui.painter()
            .rect_filled(square, 3., Color32::from_rgba_unmultiplied(r, g, b, a));
    }
    ui.painter().rect_stroke(
        square,
        3.,
        Stroke::new(1., Color32::from_black_alpha(46)),
        egui::StrokeKind::Inside,
    );
    40.
}

fn display(ui: &Ui, r: Rect, text: &str, rgba: Option<[u8; 4]>, ink: Color32, arrow: bool) {
    let mut text_rect = r;
    text_rect.min.x += rgba.map_or(13., |color| swatch(ui, r, color));
    if arrow {
        text_rect.max.x -= r.width().mul_add(0.08, 11.).min(29.);
        let c = r.right_center() - Vec2::X * if r.width() < 130. { 12. } else { 19. };
        let d = if r.width() < 130. { 4. } else { 6. };
        ui.painter().add(egui::Shape::line(
            vec![
                c + vec2(-d, -d * 0.5),
                c + vec2(0., d * 0.5),
                c + vec2(d, -d * 0.5),
            ],
            Stroke::new(1.25, ink),
        ));
    }
    let available = text_rect.width();
    let size = if available < 83. {
        11.5
    } else if available < 105. {
        13.
    } else {
        14.
    };
    label(ui, text_rect, Align2::LEFT_CENTER, text, size, ink);
}

fn dropdown(
    ui: &mut Ui,
    r: Rect,
    id: &str,
    current: &str,
    color: Option<[u8; 4]>,
    draw: impl FnOnce(&mut Ui),
) {
    let response = ui.interact(r, ui.make_persistent_id(id), Sense::click());
    ui.painter().rect_filled(
        r,
        8.,
        if response.hovered() {
            Color32::from_rgb(245, 251, 248)
        } else {
            WHITE
        },
    );
    display(ui, r, current, color, NAVY, true);
    egui::Popup::menu(&response)
        .width(r.width())
        .frame(egui::Frame::NONE.fill(PANEL).corner_radius(8))
        .show(|ui| {
            ui.set_width(r.width());
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() * 0.52).min(300.))
                .auto_shrink([false, true])
                .show(ui, draw);
        });
}

fn option(ui: &mut Ui, text: &str, color: Option<[u8; 4]>, active: bool) -> bool {
    let (row, res) = ui.allocate_exact_size(vec2(ui.available_width(), 39.), Sense::click());
    if res.hovered() || active {
        ui.painter().rect_filled(row, 4., NAVY);
    }
    display(
        ui,
        row,
        text,
        color,
        if active { MINT } else { WHITE },
        false,
    );
    ui.painter().hline(
        row.x_range(),
        row.bottom(),
        Stroke::new(0.7, Color32::from_black_alpha(52)),
    );
    if res.clicked() {
        ui.close();
        true
    } else {
        false
    }
}

fn custom(ui: &mut Ui, form: &mut Form, ink: Color32) {
    let rect = inset(row(ui, 39.));
    for (i, label) in ["W", "H"].into_iter().enumerate() {
        let r = Rect::from_min_size(
            rect.min + Vec2::X * (rect.width() * 0.5 * i as f32),
            vec2(rect.width() * 0.5 - 2., 35.),
        );
        ui.painter().text(
            r.left_center() + Vec2::X * 3.,
            Align2::LEFT_CENTER,
            label,
            theme::font_regular(12.),
            ink,
        );
        ui.place(
            Rect::from_min_max(r.min + Vec2::X * 23., r.max),
            egui::DragValue::new(&mut form.size[i])
                .range(64..=8192)
                .speed(1.)
                .suffix(" px"),
        );
    }
}

fn pair(ui: &mut Ui, title: &'static str, note: Option<[u32; 2]>, ink: Color32) -> Rect {
    let dark = ink == WHITE;
    let r = inset(row(ui, if dark { 45. } else { 57. }));
    let mut left = r;
    left.max.x = left.left() + r.width() * 0.4;
    if note.is_some() {
        left.max.y = r.top() + r.height() * 0.65;
    }
    label(
        ui,
        left,
        Align2::LEFT_CENTER,
        title,
        if left.width() < 100. { 12. } else { 14.5 },
        ink,
    );
    if let Some([w, h]) = note {
        ui.painter_at(r).text(
            left.left_bottom() - Vec2::Y * 8.,
            Align2::LEFT_TOP,
            format!("{w} × {h}"),
            theme::font_regular(10.),
            if dark { Color32::from_gray(205) } else { MUTED },
        );
    }
    Rect::from_center_size(
        pos2(r.left() + r.width() * 0.7, r.center().y),
        vec2(r.width() * 0.6, if dark { 36. } else { 43. }),
    )
}

fn choices(ui: &mut Ui, f: &mut Form, create: bool, element: bool) {
    let ink = if create { NAVY } else { WHITE };
    f.load(create);
    selector(ui, f, ink);
    if f.sizing == Sizing::Custom {
        custom(ui, f, ink);
    }
    let r = pair(ui, "Resolution", Some(f.size), ink);
    let short = f.size[0].min(f.size[1]);
    let text = match f.sizing {
        Sizing::Custom => "Custom".into(),
        Sizing::Auto => "Auto".into(),
        _ if create => resolution(short),
        _ => format!("{short}p"),
    };
    let mut pick = false;
    dropdown(ui, r, "resolution", &text, None, |ui| {
        if option(ui, "Auto from media…", None, f.sizing == Sizing::Auto) {
            pick = true;
        }
        for pixels in SIZES {
            let size = dimensions((f.size[0], f.size[1]), pixels);
            if size[0].max(size[1]) > 8192 {
                continue;
            }
            if option(
                ui,
                &resolution(pixels),
                None,
                pixels == short && matches!(f.sizing, Sizing::Ratio(_)),
            ) {
                f.size = size;
                f.sizing = match_ratio(size).map_or(Sizing::Custom, Sizing::Ratio);
                f.error.clear();
            }
        }
        if option(ui, "Custom", None, f.sizing == Sizing::Custom) {
            f.sizing = Sizing::Custom;
            f.error.clear();
        }
    });
    let r = pair(ui, "Frame Rate", None, ink);
    let num = f.fps.numerator as f64 / f.fps.denominator as f64;
    let text = if f.fps.denominator == 1 {
        format!("{num} fps")
    } else {
        format!("{num:.2} fps")
    };
    dropdown(ui, r, "frame-rate", &text, None, |ui| {
        for fps in RATES {
            if option(ui, &format!("{fps} fps"), None, num == fps as f64) {
                f.fps = FrameRate {
                    numerator: fps,
                    denominator: 1,
                };
                f.error.clear();
            }
        }
    });
    let r = pair(ui, "Background", None, ink);
    if element {
        ui.painter()
            .rect_filled(r, 8., Color32::from_white_alpha(103));
        display(ui, r, "Transparent", Some([0; 4]), MUTED, false);
    } else {
        let text = COLORS
            .iter()
            .find(|x| x.1 == f.color)
            .map_or("Custom", |x| x.0);
        dropdown(ui, r, "background", text, Some(f.color), |ui| {
            for (name, color) in COLORS {
                if option(ui, name, Some(color), f.color == color) {
                    f.color = color;
                }
            }
        });
    }
    ui.add_space(if create { 7. } else { 4. });
    let mut r = inset(row(ui, 37.));
    if f.media.is_some() {
        r.max.x -= 34.;
    }
    let hit = ui.interact(
        r,
        ui.make_persistent_id("choose-size-from-file"),
        Sense::click(),
    );
    let busy = f.picker.busy();
    let hint = if busy {
        "Opening media…"
    } else if let Some(file) = &f.media {
        file.name.as_str()
    } else {
        "Auto from photo or video…"
    };
    let color = if create { NAVY } else { MINT };
    ui.painter().rect_filled(
        r,
        7.,
        color.gamma_multiply(if hit.hovered() { 0.15 } else { 0.065 }),
    );
    widgets::paint_icon(
        ui.painter(),
        widgets::Icon::Media,
        Rect::from_center_size(r.left_center() + Vec2::X * 16., Vec2::splat(17.)),
        color,
    );
    label(
        ui,
        Rect::from_min_max(r.min + Vec2::X * 33., r.max - Vec2::X * 6.),
        Align2::LEFT_CENTER,
        hint,
        12.5,
        color,
    );
    if (hit
        .on_hover_text("Use the file's dimensions for the canvas")
        .clicked()
        || pick)
        && !busy
    {
        f.error.clear();
        f.picker.pick(ui.ctx());
    }
    if f.media.is_some() {
        if glyph(
            ui,
            Rect::from_min_size(r.right_top(), vec2(34., 37.)),
            "Remove media",
            widgets::Icon::Close,
            ink,
        ) {
            f.media = None;
            f.sizing = match_ratio(f.size).map_or(Sizing::Custom, Sizing::Ratio);
        } else {
            let r = inset(row(ui, 35.));
            let click = ui.interact(r, ui.make_persistent_id("first-layer"), Sense::click());
            if click.clicked() {
                f.include = !f.include;
            }
            let box_rect =
                Rect::from_center_size(r.left_center() + Vec2::X * 15., Vec2::splat(16.));
            ui.painter()
                .rect_filled(box_rect, 4., if f.include { NAVY } else { WHITE });
            ui.painter().rect_stroke(
                box_rect,
                4.,
                Stroke::new(1., NAVY),
                egui::StrokeKind::Inside,
            );
            if f.include {
                let c = box_rect.center();
                ui.painter().add(egui::Shape::line(
                    vec![c + vec2(-4., 0.), c + vec2(-1., 3.), c + vec2(5., -4.)],
                    Stroke::new(1.7, MINT),
                ));
            }
            label(
                ui,
                Rect::from_min_max(r.min + Vec2::X * 32., r.max),
                Align2::LEFT_CENTER,
                "Add as the first layer",
                12.5,
                NAVY,
            );
        }
    }
    if !f.error.is_empty() {
        let pen = if create {
            Color32::from_rgb(159, 26, 51)
        } else {
            Color32::from_rgb(255, 173, 180)
        };
        let galley = ui.painter().layout(
            f.error.clone(),
            theme::font_regular(12.),
            pen,
            ui.available_width() * 0.82,
        );
        let r = inset(row(ui, galley.size().y + 7.));
        ui.painter().galley(r.min + Vec2::Y * 3., galley, pen);
    }
}

pub(super) fn create(ctx: &egui::Context, app: &mut MotionApp) {
    if !app.create_dialog {
        app.composition.new = None;
        return;
    }
    let new = app.composition.new.get_or_insert_with(|| {
        let element =
            app.page == ProjectPage::Projects && app.library_section == LibrarySection::Elements;
        let title = next_name(&app.projects, element);
        New {
            element,
            default_title: title.clone(),
            title,
            draft: Default::default(),
        }
    });
    let mut cancel = false;
    let mut confirm = false;
    let close = sheet(ctx, "new-project-modal", PAPER, false, |ui, max_h| {
        // Neither an expanded form nor a software keyboard can scroll the
        // actions out of reach. Reserve the bottom row before laying out fields.
        let footer = 76_f32.min(max_h);
        scroll_body(ui, max_h - footer, |ui| {
            ui.add_space(27.);
            let tabs = inset(row(ui, 44.));
            ui.painter().rect_filled(tabs, 8., WHITE);
            for (i, title) in ["PROJECT", "ELEMENT"].into_iter().enumerate() {
                let tab = Rect::from_min_size(
                    tabs.min + Vec2::X * tabs.width() * 0.5 * i as f32,
                    vec2(tabs.width() * 0.5, tabs.height()),
                )
                .shrink(3.);
                let selected = new.element == (i == 1);
                let tab_btn = ui.interact(tab, ui.make_persistent_id(title), Sense::click());
                if selected || tab_btn.hovered() {
                    ui.painter()
                        .rect_filled(tab, 7., if selected { NAVY } else { PAPER });
                }
                ui.painter().text(
                    tab.center(),
                    Align2::CENTER_CENTER,
                    title,
                    theme::font_medium(13.),
                    if selected { MINT } else { NAVY },
                );
                if tab_btn.clicked() && !selected {
                    new.element = i == 1;
                    if new.title == new.default_title || new.title.trim().is_empty() {
                        new.default_title = next_name(&app.projects, new.element);
                        new.title.clone_from(&new.default_title);
                    }
                }
            }
            ui.add_space(26.);
            let name = inset(row(ui, 34.)).shrink2(vec2(3., 0.));
            field(ui, name, "new-title", &mut new.title, NAVY, true);
            ui.add_space(10.);
            choices(ui, &mut new.draft, true, new.element);
        });
        let actions = inset(row(ui, footer)).shrink2(vec2(0., (footer - 46.).max(0.) * 0.5));
        let mut back = actions;
        back.max.x = back.left() + actions.height().min(actions.width() * 0.25);
        let mut primary = actions;
        primary.min.x = back.right() + 10.;
        ui.painter().rect_filled(back, 9., WHITE);
        cancel = glyph(ui, back, "Close creation", widgets::Icon::Close, NAVY);
        let label = if new.element {
            "CREATE ELEMENT"
        } else {
            "CREATE PROJECT"
        };
        let good = !new.title.trim().is_empty() && new.draft.valid();
        let hit = ui.interact(
            primary,
            ui.make_persistent_id("confirm-new"),
            if good { Sense::click() } else { Sense::hover() },
        );
        let (fill, ink) = if !good {
            (Color32::from_rgb(215, 219, 226), MUTED)
        } else if hit.is_pointer_button_down_on() {
            (MINT, NAVY)
        } else if hit.hovered() || hit.has_focus() {
            (PANEL, MINT)
        } else {
            (NAVY, MINT)
        };
        ui.painter().rect_filled(primary, 9., fill);
        ui.painter_at(primary).text(
            primary.center(),
            Align2::CENTER_CENTER,
            label,
            theme::font_semibold(14.),
            ink,
        );
        if good {
            confirm = hit
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked();
        } else {
            hit.on_hover_text(if new.title.trim().is_empty() {
                "Enter a name"
            } else {
                "Check the project dimensions"
            });
        }
    });
    if close || cancel {
        app.create_dialog = false;
        app.composition.new = None;
    } else if confirm {
        match new.document(ctx) {
            Ok(doc) => start(ctx, app, doc),
            Err(e) => new.draft.error = e,
        }
    }
}

fn settings(
    ctx: &egui::Context,
    form: &mut Form,
    state: &mut EditorState,
    status: &str,
    ms: u64,
) -> (bool, Option<Action>) {
    let mut cancel = false;
    let mut apply = false;
    let mut action = None;
    let mut camera = false;
    let close = surface(ctx, "project-settings", PANEL, false, |ui| {
        let r = row(ui, 40.);
        cancel = glyph(
            ui,
            Rect::from_min_size(r.min, Vec2::splat(40.)),
            "Close settings",
            widgets::Icon::Close,
            WHITE,
        );
        let more_rect = Rect::from_center_size(r.right_center() - Vec2::X * 23., Vec2::splat(36.));
        widgets::paint_icon(
            ui.painter(),
            widgets::Icon::More,
            more_rect.shrink(7.),
            WHITE,
        );
        let more = ui.interact(
            more_rect,
            ui.make_persistent_id("more-settings"),
            Sense::click(),
        );
        egui::Popup::menu(&more).show(|ui| {
            ui.set_max_width(222.);
            ui.spacing_mut().interact_size.y = 31.;
            ui.checkbox(&mut state.show_grid, "Grid");
            ui.checkbox(&mut state.camera_view, "Active Camera View");
            ui.checkbox(&mut state.looping, "Loop");
            ui.add(egui::Slider::new(&mut state.zoom_pct, 40..=300).suffix("%"));
            if ui.button("Add marker").clicked() {
                state.add_marker();
                ui.close();
            }
            if ui.button("Camera Options").clicked() {
                camera = true;
                ui.close();
            }
            ui.separator();
            if ui.button("Save").clicked() {
                action = Some(Action::Save);
                ui.close();
            }
            if ui.button("Save to session").clicked() {
                action = Some(Action::Session);
                ui.close();
            }
            if ui.button("Save as ZIP").clicked() {
                action = Some(Action::Export(Format::Project, form.size[0], form.size[1]));
                ui.close();
            }
            if !status.is_empty() {
                ui.small(status);
            }
        });
        let element = state
            .project
            .metadata
            .get("exoalign.library.element")
            .is_some_and(|v| *v == true);
        choices(ui, form, false, element);
        ui.add_space(6.);
        let r = inset(row(ui, 42.));
        let save = Rect::from_min_size(r.right_top() - Vec2::X * 76., vec2(76., 36.));
        let time = ms / 1000;
        let text = format!("Total Edit Time  {:02}:{:02}", time / 60, time % 60);
        label(
            ui,
            Rect::from_min_max(r.min, save.left_bottom()),
            Align2::LEFT_CENTER,
            text,
            if r.width() < 250. { 10. } else { 11.5 },
            Color32::from_gray(195),
        );
        ui.painter().rect_filled(save, 7., NAVY);
        ui.painter().text(
            save.center(),
            Align2::CENTER_CENTER,
            "Apply",
            theme::font_medium(13.5),
            if form.valid() { MINT } else { MUTED },
        );
        apply = ui
            .interact(save, ui.make_persistent_id("apply-canvas"), Sense::click())
            .clicked();
        ui.add_space(11.);
    });
    if apply || action.is_some() || camera {
        if !form.valid() {
            return (false, None);
        }
        let old = Form::for_editor(state);
        if old.size != form.size
            || old.fps != form.fps
            || old.color != form.color
            || old.sizing != form.sizing
        {
            if let Err(msg) = form.apply(state) {
                form.error = msg;
                return (false, None);
            }
        }
        if camera {
            state.tab = InspectorTab::Camera;
            state.inspector_open = true;
        }
        return (true, action);
    }
    (close || cancel, None)
}

fn bytes(n: u64) -> String {
    match n {
        1_000_000_000.. => format!("{:.1} GB", n as f64 / 1e9),
        1_000_000.. => format!("{:.1} MB", n as f64 / 1e6),
        _ => format!("{} KB", n.div_ceil(1000)),
    }
}

impl Share {
    fn size(&self, p: &Project) -> [u32; 2] {
        if self.format == Format::Project {
            return [p.width, p.height];
        }
        let mut size = self
            .pixels
            .map_or([p.width, p.height], |v| dimensions((p.width, p.height), v));
        if self.format == Format::Mp4 {
            size = size.map(|v| v.div_ceil(2) * 2)
        }
        size
    }

    fn estimate(&self, state: &EditorState) -> u64 {
        let [w, h] = self.size(&state.project);
        let pixels = f64::from(w) * f64::from(h);
        let seconds = f64::from(state.duration_sec);
        let fps = f64::from(state.fps());
        match self.format {
            Format::Mp4 => ((pixels * fps * 0.16 / 8. + 24_000.) * seconds) as u64,
            Format::Gif => (pixels * fps.min(50.) * seconds * 0.4) as u64,
            _ => {
                let media = state
                    .project
                    .media
                    .iter()
                    .map(|m| m.uri.len() as u64 * 3 / 4)
                    .sum::<u64>();
                let fonts = state
                    .project
                    .metadata
                    .get("exoalign.fonts")
                    .and_then(|v| v.as_object())
                    .into_iter()
                    .flat_map(|m| m.values())
                    .filter_map(|v| v.as_str())
                    .map(|v| v.len() as u64 * 3 / 4)
                    .sum::<u64>();
                media + fonts + 1024 + state.layers.len() as u64 * 640
            }
        }
    }

    fn show(
        &mut self,
        ctx: &egui::Context,
        state: &EditorState,
        space: Option<u64>,
    ) -> (bool, Option<Action>) {
        let mut cancel = false;
        let mut go = false;
        let p = &state.project;
        let fps = state.fps();
        let [w, h] = self.size(p);
        let small = is_home_mobile_layout(ctx.content_rect().width());
        let height = if small {
            ctx.content_rect().height()
        } else {
            (ctx.content_rect().height() - 40.).clamp(380., 680.)
        };
        let close = surface(ctx, "export-and-share", PAPER, true, |ui| {
            let top = row(ui, 52.);
            ui.painter().rect_filled(
                top,
                egui::CornerRadius {
                    nw: if small { 0 } else { 20 },
                    ne: if small { 0 } else { 20 },
                    ..Default::default()
                },
                WHITE,
            );
            ui.painter().text(
                top.center(),
                Align2::CENTER_CENTER,
                "Export & Share",
                theme::font_bold(18.),
                NAVY,
            );
            cancel = glyph(
                ui,
                Rect::from_center_size(top.left_center() + Vec2::X * 24., Vec2::splat(44.)),
                "Cancel export",
                widgets::Icon::Close,
                NAVY,
            );
            ui.painter()
                .hline(top.x_range(), top.bottom(), Stroke::new(1., PAPER));
            let seconds = state.duration_sec.round() as u32;
            let row_one = if let Some(n) = space {
                ("Available Space", bytes(n))
            } else {
                (
                    "Duration",
                    format!("{:02}:{:02}", seconds / 60, seconds % 60),
                )
            };
            for (name, val) in [
                row_one,
                ("File size (estimate)", bytes(self.estimate(state))),
            ] {
                let r = row(ui, if height < 610. { 42. } else { 55. });
                ui.painter().rect_filled(r, 0., WHITE);
                let size = if r.width() < 300. { 13. } else { 15. };
                let inner = r.shrink2(vec2(15., 0.));
                label(ui, inner, Align2::LEFT_CENTER, name, size, NAVY);
                label(ui, inner, Align2::RIGHT_CENTER, val, size, NAVY);
            }
            ui.add_space(15.);
            for (format, title, icon) in [
                (Format::Mp4, "Video", widgets::Icon::Movie),
                (Format::Gif, "GIF", widgets::Icon::Loop),
                (Format::Project, "Project ZIP", widgets::Icon::Layers),
            ] {
                let selected = format == self.format;
                let r = row(ui, if height < 610. { 60. } else { 68. }).shrink2(vec2(15., 0.));
                let hit = ui.interact(r, ui.make_persistent_id(title), Sense::click());
                ui.painter().rect_filled(
                    r,
                    7.,
                    if hit.hovered() {
                        Color32::from_rgb(242, 251, 247)
                    } else {
                        WHITE
                    },
                );
                let center = r.left_center() + Vec2::X * 28.;
                ui.painter().circle_filled(center, 14., NAVY);
                ui.painter().circle_filled(
                    center,
                    if selected { 9. } else { 12.5 },
                    if selected { MINT } else { WHITE },
                );
                widgets::paint_icon(
                    ui.painter(),
                    icon,
                    Rect::from_center_size(center + Vec2::X * 40., Vec2::splat(23.)),
                    NAVY,
                );
                let x = center.x + 66.;
                ui.painter().text(
                    pos2(x, center.y - 9.),
                    Align2::LEFT_CENTER,
                    title,
                    theme::font_bold(16.),
                    NAVY,
                );
                let details = match format {
                    Format::Mp4 => format!("MP4  ·  {:.2} fps", fps),
                    Format::Gif => "Animated image".into(),
                    _ => "XML, media and fonts".into(),
                };
                let hint = Rect::from_min_max(pos2(x, center.y + 1.), r.max - vec2(4., 7.));
                label(ui, hint, Align2::LEFT_CENTER, details, 11., MUTED);
                if hit.clicked() {
                    self.format = format;
                }
                ui.add_space(2.);
                if selected && format != Format::Project {
                    let box_rect = row(ui, 48.).shrink2(vec2(15., 0.));
                    let text = self
                        .pixels
                        .map_or_else(|| format!("Original · {w} × {h}"), resolution);
                    dropdown(ui, box_rect, "output-resolution", &text, None, |ui| {
                        if option(
                            ui,
                            &format!("Original · {} × {}", p.width, p.height),
                            None,
                            self.pixels.is_none(),
                        ) {
                            self.pixels = None;
                        }
                        for px in SIZES {
                            let [w, h] = dimensions((p.width, p.height), px);
                            if w.max(h) <= 8192
                                && option(ui, &resolution(px), None, self.pixels == Some(px))
                            {
                                self.pixels = Some(px);
                            }
                        }
                    });
                }
                ui.add_space(9.);
            }
            let used = ui.min_rect().height();
            ui.add_space((height - used - 108.).max(5.));
            let bottom = row(ui, 108.);
            let radius = egui::CornerRadius {
                sw: if small { 0 } else { 20 },
                se: if small { 0 } else { 20 },
                ..Default::default()
            };
            ui.painter().rect_filled(bottom, radius, WHITE);
            let [out_w, out_h] = self.size(p);
            let hint = if self.format == Format::Project {
                "Includes editable layers and effects".to_owned()
            } else {
                format!("{out_w} × {out_h} · {:.2} s", state.duration_sec)
            };
            ui.painter().text(
                bottom.center_top() + Vec2::Y * 21.,
                Align2::CENTER_CENTER,
                hint,
                theme::font_regular(12.),
                MUTED,
            );
            let button = Rect::from_center_size(
                bottom.center_top() + Vec2::Y * 67.,
                vec2(bottom.width() - 30., 50.),
            );
            let hit = ui.interact(
                button,
                ui.make_persistent_id("confirm-export"),
                Sense::click(),
            );
            ui.painter()
                .rect_filled(button, 6., if hit.hovered() { PANEL } else { NAVY });
            ui.painter().text(
                button.center(),
                Align2::CENTER_CENTER,
                "Export",
                theme::font_medium(19.),
                MINT,
            );
            go = hit.clicked();
        });
        let [w, h] = self.size(p);
        (
            cancel || close || go,
            go.then_some(Action::Export(self.format, w, h)),
        )
    }
}
