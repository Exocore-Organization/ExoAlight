//! Layer menu shared by the phone header, desktop and MCP.
use crate::{
    audio,
    state::{EditorState, FillMediaFit, GroupMode, Layer, LayerKind},
    theme, widgets,
};
use eframe::egui::{self, Color32, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Display {
    pub fit: FillMediaFit,
    pub flip_x: bool,
    pub flip_y: bool,
    pub label: Option<[u8; 3]>,
}
impl Default for Display {
    fn default() -> Self {
        Self {
            fit: FillMediaFit::Contain,
            flip_x: false,
            flip_y: false,
            label: None,
        }
    }
}
impl Display {
    pub fn unchanged(&self) -> bool {
        *self == Self::default()
    }
}

fn outline(s: &mut EditorState) -> Result<(), String> {
    let v = s.selected().ok_or("Select a media layer")?;
    let mut shape = Layer::new(
        format!("{} · Outline", v.name),
        LayerKind::Shape,
        "Rectangle",
        Color32::WHITE,
        v.start_sec,
        v.end_sec,
    );
    shape.end_sec = v.end_sec;
    shape.position = v.position;
    shape.rotation = v.rotation;
    shape.scale = v.scale;
    shape.skew_x = v.skew_x;
    shape.skew_y = v.skew_y;
    shape.transform_keyframes = v.transform_keyframes.clone();
    shape.transform_easing = v.transform_easing;
    let mut width = 1.;
    let mut height = 1.;
    if v.media_display.fit == FillMediaFit::Contain {
        if let Some((_, [w, h])) = s.image_previews.get(&v.id) {
            let ratio = (*w as f32 / (*h).max(1) as f32)
                / (s.project.width as f32 * v.scale[0].abs().max(0.001)
                    / (s.project.height as f32 * v.scale[1].abs().max(0.001)));
            width = ratio.min(1.);
            height = ratio.recip().min(1.);
        }
    }
    let x = (1. - width) / 2.;
    let y = (1. - height) / 2.;
    shape.vector = Some(crate::vector::Path {
        contours: vec![crate::vector::Contour {
            points: vec![[x, y], [1. - x, y], [1. - x, 1. - y], [x, 1. - y]],
            smooth: false,
        }],
        keys: vec![],
    });
    if !s.create_group_from_selection(GroupMode::Mask) {
        return Err("Select the source layer".into());
    }
    let group = s.selected_mut().unwrap();
    group.name = shape.name.clone();
    group.children.insert(0, shape);
    s.status = Some("Editable outline created. Open the group to edit its points.".into());
    Ok(())
}

pub(crate) fn apply(s: &mut EditorState, key: &str) -> Result<(), String> {
    let layer = s
        .selected()
        .filter(|l| l.kind == LayerKind::Media)
        .ok_or("Select one media layer")?;
    match key {
        "save_element" => {
            s.save_element = true;
            return Ok(());
        }
        "extract" => return audio::extract(s).map(|_| ()),
        _ if audio::is_audio(layer) => return Err("Select an image or video".into()),
        "outline" => return outline(s),
        "clip" => {
            let index = s
                .active_layers()
                .iter()
                .position(|l| l.id == layer.id)
                .ok_or("Open the selected group")?;
            let below = s
                .active_layers()
                .get(index + 1)
                .filter(|l| {
                    !audio::is_audio(l) && !matches!(l.kind, LayerKind::Camera | LayerKind::Null)
                })
                .ok_or("Place this layer immediately above an image, shape or text layer")?
                .id
                .clone();
            s.select_siblings(vec![layer.id.clone(), below])?;
            if !s.create_group_from_selection(GroupMode::Mask) {
                return Err("Could not make mask".into());
            }
            let group = s.selected_mut().unwrap();
            group.children.swap(0, 1);
            group.name = "Clipping Mask".into();
            return Ok(());
        }
        "flip_x" | "flip_y" | "fit" | "fill" | "stretch" => {}
        _ => return Err("Unknown media action".into()),
    }
    let time = s.playhead_sec;
    let tolerance = 0.5 / s.fps();
    s.record_history();
    let l = s.selected_mut().unwrap();
    match key {
        "flip_x" => l.media_display.flip_x ^= true,
        "flip_y" => l.media_display.flip_y ^= true,
        _ => {
            l.position = [0.5, 0.5];
            l.scale = [1., 1.];
            l.media_display.fit = match key {
                "fit" => FillMediaFit::Contain,
                "fill" => FillMediaFit::Cover,
                _ => FillMediaFit::Stretch,
            };
            l.update_pose_keys(time, tolerance);
        }
    }
    s.dirty = true;
    Ok(())
}

pub(crate) fn menu(ui: &mut egui::Ui, s: &mut EditorState) {
    let button = widgets::icon_button(ui, widgets::Icon::More, false, "Media options");
    let Some(l) = s.selected() else { return };
    let audio = audio::is_audio(l);
    let clip = s
        .project
        .tracks
        .iter()
        .find(|t| t.id == l.id)
        .and_then(|t| t.clips.first());
    let media = clip.and_then(|c| s.project.media.iter().find(|m| m.id == c.media_id));
    let video = media.is_some_and(|m| m.kind == exoalight_shared::project::MediaKind::Video);
    let info_id = ui.make_persistent_id(("media-info", &l.id));
    let mut info = ui.data(|d| d.get_temp::<bool>(info_id)).unwrap_or(false);
    let mut action = None;
    let mut label = None;
    let width = 250f32.min(ui.ctx().content_rect().width() - 24.);
    let height = (ui.ctx().content_rect().bottom() - button.rect.bottom() - 22.).max(90.);
    let mut frame = egui::Frame::popup(ui.style());
    if ui.visuals().dark_mode {
        frame.fill = Color32::from_rgb(51, 55, 80);
    }
    egui::Popup::menu(&button)
        .width(width)
        .frame(frame)
        .show(|ui| {
            ui.set_width(width);
            ui.set_max_height(height);
            ui.spacing_mut().item_spacing.y = 1.;
            egui::ScrollArea::vertical()
                .max_height(height.max(90.))
                .show(ui, |ui| {
                    for (key, name) in [
                        ("save_element", "Save to My Elements"),
                        ("flip_x", "Flip Horizontally"),
                        ("flip_y", "Flip Vertically"),
                        ("fit", "Fit Composition Area"),
                        ("fill", "Fill Composition Area"),
                        ("stretch", "Stretch to Composition Area"),
                        ("clip", "Create Clipping Mask"),
                        ("outline", "Convert to Outline"),
                        ("extract", "Extract Audio"),
                        ("info", "Media Info"),
                    ] {
                        if (audio && !matches!(key, "save_element" | "info"))
                            || (key == "extract" && !video)
                        {
                            continue;
                        }
                        if matches!(key, "fit" | "clip") {
                            ui.separator();
                        }
                        let row = egui::Button::new(egui::RichText::new(name).size(14.))
                            .frame(false)
                            .min_size(Vec2::new(width - 8., 38.));
                        if ui.add(row).clicked() {
                            if key == "info" {
                                info = true
                            } else {
                                action = Some(key)
                            }
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.;
                        let size = ((width - 38.) / 7.).min(25.);
                        for c in [
                            None,
                            Some([235, 61, 26]),
                            Some([207, 55, 80]),
                            Some([233, 140, 72]),
                            Some([253, 230, 118]),
                            Some([96, 211, 195]),
                            Some([72, 170, 225]),
                        ] {
                            let base = c
                                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                                .unwrap_or(theme::palette().text_dim);
                            let b = egui::Button::new(if c.is_none() { "×" } else { "" })
                                .fill(base)
                                .selected(l.media_display.label == c);
                            if ui
                                .add_sized(Vec2::splat(size), b)
                                .on_hover_text("Timeline color")
                                .clicked()
                            {
                                label = Some(c);
                                ui.close();
                            }
                        }
                    });
                });
        });
    if info {
        let modal = egui::Modal::new(info_id).show(ui.ctx(), |ui| {
            ui.set_max_width(width);
            ui.heading("Media Info");
            ui.label(&l.name);
            if let Some(m) = media {
                if let (Some(w), Some(h)) = (m.width, m.height) {
                    ui.label(format!("{w} × {h} px"));
                }
                if let Some(ms) = m.duration_ms {
                    ui.label(format!("Duration   {:.3} s", ms as f64 / 1000.));
                }
                if let Some((mime, payload)) = m.uri.split_once(';') {
                    ui.label(format!(
                        "{}   ·   {:.2} MiB",
                        mime.trim_start_matches("data:"),
                        payload.len() as f64 * 0.75 / 1048576.
                    ));
                }
            }
            ui.label(format!(
                "Timeline   {:.2} – {:.2} s",
                l.start_sec, l.end_sec
            ));
            if ui.button("Done").clicked() {
                ui.close()
            }
        });
        info = !modal.should_close();
    }
    ui.data_mut(|d| d.insert_temp(info_id, info));
    if let Some(c) = label {
        s.record_history();
        s.selected_mut().unwrap().media_display.label = c;
        s.dirty = true;
    }
    if let Some(key) = action {
        if let Err(e) = apply(s, key) {
            s.status = Some(e);
        }
    }
}
