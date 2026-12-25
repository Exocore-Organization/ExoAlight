//! Selection is temporary and scoped to a single transform channel. Use the
//! original timestamps for identity so older sub-frame keys stay distinct.
use crate::{
    state::{EditorState, InspectorTab, TransformKeyframe},
    theme,
};
use eframe::egui::{self, Align2, Sense, Vec2};
use std::collections::BTreeSet;

#[derive(Default)]
pub struct KeySelection {
    times: BTreeSet<u32>,
    message: Option<&'static str>,
}

impl KeySelection {
    pub fn contains(&self, time: f32) -> bool {
        self.times.contains(&time.to_bits())
    }

    fn toggle(&mut self, time: f32) {
        self.message = None;
        if !self.times.insert(time.to_bits()) {
            self.times.remove(&time.to_bits());
        }
    }
}

#[derive(Clone, Copy)]
pub enum Edit {
    Shift(i64),
    Duplicate,
    Delete,
}

impl EditorState {
    pub fn editing_keys(&self) -> bool {
        self.inspector_open
            && self.tab == InspectorTab::Transform
            && !self.transform_curve_open
            && self.key_selection.is_some()
    }

    pub fn pick_key(&mut self, time: f32) {
        if self.editing_keys() {
            self.key_selection.as_mut().unwrap().toggle(time);
        }
        self.playing = false;
        self.seek(time);
    }

    fn selected_key(&self, k: &TransformKeyframe) -> bool {
        k.channel == self.transform_channel
            && self
                .key_selection
                .as_ref()
                .is_some_and(|s| s.contains(k.time_sec))
    }

    // Plan the entire edit first. Vacated frames are free for a move, but
    // originals still occupy their frames when duplicating.
    fn destinations(&self, edit: Edit) -> Result<Vec<TransformKeyframe>, &'static str> {
        let layer = self.selected().ok_or("Select a layer")?;
        let fps = self.fps();
        let frame = |t: f32| (t * fps).round() as i64;
        let keys = &layer.transform_keyframes;
        let selected = keys.iter().filter(|k| self.selected_key(k));
        let first = selected
            .clone()
            .map(|k| frame(k.time_sec))
            .min()
            .ok_or("Select keys first")?;
        let delta = match edit {
            Edit::Delete => return Ok(Vec::new()),
            Edit::Shift(n) => n,
            Edit::Duplicate => frame(self.playhead_sec).saturating_sub(first),
        };
        let mut occupied: BTreeSet<_> = keys
            .iter()
            .filter(|k| {
                k.channel == self.transform_channel
                    && (matches!(edit, Edit::Duplicate) || !self.selected_key(k))
            })
            .map(|k| frame(k.time_sec))
            .collect();
        let mut moved = Vec::new();
        for k in selected {
            let dest = frame(k.time_sec).saturating_add(delta);
            let time = dest as f32 / fps;
            if time < layer.start_sec.max(0.) || time > layer.end_sec.min(self.duration_sec) {
                return Err("Keep all keys inside the clip");
            }
            if !occupied.insert(dest) {
                return Err("A key already occupies that frame");
            }
            let mut copy = k.clone();
            copy.time_sec = time;
            moved.push(copy);
        }
        Ok(moved)
    }

    pub fn edit_keys(&mut self, edit: Edit) {
        if !self.editing_keys() || matches!(edit, Edit::Shift(0)) {
            return;
        }
        let moved = match self.destinations(edit) {
            Ok(moved) => moved,
            Err(message) => {
                self.key_selection.as_mut().unwrap().message = Some(message);
                return;
            }
        };
        self.record_history();
        let selection = self.key_selection.take().unwrap();
        let channel = self.transform_channel;
        let keys = &mut self.selected_mut().unwrap().transform_keyframes;
        if !matches!(edit, Edit::Duplicate) {
            keys.retain(|k| k.channel != channel || !selection.contains(k.time_sec));
        }
        let times = moved.iter().map(|k| k.time_sec.to_bits()).collect();
        keys.extend(moved);
        keys.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
        self.key_selection = Some(KeySelection {
            times,
            message: None,
        });
        self.dirty = true;
        self.playing = false;
        self.seek(self.playhead_sec);
    }
}

/// Shared by the precision strip and timeline. Store the press location since
/// egui clears press_origin on release. Never mutate the project mid-gesture.
pub fn drag_frames(response: &egui::Response, points_per_frame: f32) -> Option<i64> {
    let id = response.id.with("key-press");
    let ctx = &response.ctx;
    if response.drag_started() {
        ctx.data_mut(|d| d.remove::<f32>(id));
        let origin = ctx.input(|i| i.pointer.press_origin())?;
        let delta = response.total_drag_delta().unwrap_or_default();
        if delta.x.abs() <= delta.y.abs() {
            return None;
        }
        ctx.data_mut(|d| d.insert_temp(id, origin.x));
    }
    if !response.dragged() && !response.drag_stopped() {
        return None;
    }
    let start = ctx.data_mut(|d| {
        if response.drag_stopped() {
            d.remove_temp::<f32>(id)
        } else {
            d.get_temp::<f32>(id)
        }
    })?;
    if ctx.input(|i| !i.focused || i.key_pressed(egui::Key::Escape)) {
        ctx.data_mut(|d| d.remove::<f32>(id));
        return None;
    }
    let end = response.interact_pointer_pos()?.x;
    Some(((end - start) / points_per_frame).round() as i64)
}

pub fn panel(ui: &mut egui::Ui, state: &mut EditorState) {
    let palette = theme::palette();
    let fps = state.fps();
    let mut times: Vec<_> = state
        .selected()
        .unwrap()
        .transform_keyframes
        .iter()
        .filter(|k| k.channel == state.transform_channel)
        .map(|k| k.time_sec)
        .collect();
    times.sort_by(f32::total_cmp);
    let count = state.key_selection.as_ref().unwrap().times.len();
    ui.spacing_mut().item_spacing = Vec2::new(4., 4.);
    ui.spacing_mut().interact_size.y = 30.;
    let width = ui.available_width();
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("{count} selected"))
                .size(11.)
                .strong(),
        );
        let all = count == times.len();
        if ui
            .add_enabled(
                !times.is_empty(),
                egui::Button::new(if all { "None" } else { "All keys" }),
            )
            .clicked()
        {
            let selection = state.key_selection.as_mut().unwrap();
            selection.times.clear();
            selection.message = None;
            if !all {
                selection.times.extend(times.iter().map(|t| t.to_bits()));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(egui::RichText::new("Done").color(palette.accent))
                .clicked()
            {
                state.key_selection = None;
            }
            crate::inspector::transform_reset_menu(ui, state);
        });
    });
    if state.key_selection.is_none() {
        return;
    }
    if times.is_empty() {
        ui.add_space(8.);
        ui.label("No keys on this track. Tap Done and use the diamond to add one.");
        return;
    }
    let mut pick = None;
    egui::ScrollArea::horizontal()
        .id_salt(("key-list", state.transform_channel as u8))
        .max_height(38.)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for time in times {
                    let selected = state.key_selection.as_ref().unwrap().contains(time);
                    let frame = time * fps;
                    let label = if (frame - frame.round()).abs() > 0.001 {
                        format!("{frame:.2}f")
                    } else {
                        format!("{frame:.0}f")
                    };
                    let mut button = egui::Button::new(
                        egui::RichText::new(label).size(12.).color(if selected {
                            palette.ink
                        } else {
                            palette.text
                        }),
                    )
                    .min_size(Vec2::new(46., 34.))
                    .fill(if selected {
                        palette.mint
                    } else {
                        palette.surface
                    });
                    if (time - state.playhead_sec).abs() < 0.5 / fps {
                        button = button.stroke(egui::Stroke::new(1.5, palette.text));
                    }
                    if ui.add(button).clicked() {
                        pick = Some(time);
                    }
                }
            });
        });
    if let Some(time) = pick {
        state.pick_key(time);
    }
    let selection = state.key_selection.as_ref().unwrap();
    let mut edit = None;
    ui.add_enabled_ui(!selection.times.is_empty(), |ui| {
        ui.horizontal(|ui| {
            if ui.add_sized([42., 34.], egui::Button::new("−1f")).clicked() {
                edit = Some(Edit::Shift(-1));
            }
            let (rect, drag) =
                ui.allocate_exact_size(Vec2::new(width - 92., 34.), Sense::click_and_drag());
            let delta = drag_frames(&drag, 6.);
            let label = delta.map_or_else(|| "Drag to shift".into(), |n| format!("{n:+} frames"));
            ui.painter().rect_filled(
                rect,
                6.,
                if drag.dragged() {
                    palette.accent_soft
                } else {
                    palette.surface
                },
            );
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                theme::font_semibold(12.),
                palette.text,
            );
            if let Some(n) = delta.filter(|_| drag.drag_stopped()) {
                edit = Some(Edit::Shift(n));
            }
            if ui.add_sized([42., 34.], egui::Button::new("+1f")).clicked() {
                edit = Some(Edit::Shift(1));
            }
        });
        ui.horizontal(|ui| {
            if ui
                .add_sized([width * 0.64, 32.], egui::Button::new("Duplicate here"))
                .clicked()
            {
                edit = Some(Edit::Duplicate);
            }
            if ui
                .add_sized(
                    [width * 0.36 - 4., 32.],
                    egui::Button::new(egui::RichText::new("Delete").color(palette.danger)),
                )
                .clicked()
            {
                edit = Some(Edit::Delete);
            }
        });
    });
    if let Some(edit) = edit {
        state.edit_keys(edit);
    }
    let selection = state.key_selection.as_ref().unwrap();
    let hint = if selection.times.is_empty() {
        "Tap frame numbers to select keys"
    } else {
        "Scrub to place copies at the playhead"
    };
    ui.label(
        egui::RichText::new(selection.message.unwrap_or(hint))
            .size(11.)
            .color(if selection.message.is_some() {
                palette.danger
            } else {
                palette.text_muted
            }),
    );
}
