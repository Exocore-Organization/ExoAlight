//! Frame-based shot assembly. Work on the same temporary editor as the other
//! MCP tools. Only workspace::save commits a complete, validated operation.
use super::*;
use crate::state::LayerKind;

fn visual(l: &Layer) -> bool {
    !crate::audio::is_audio(l) && !matches!(l.kind, LayerKind::Null | LayerKind::Camera)
}

pub(super) fn cut(s: &mut EditorState, a: &Value) -> Result<Value, String> {
    let start = a["start_frame"].as_i64().ok_or("Missing start")?;
    let end = a["end_frame"].as_i64().ok_or("Missing end")?;
    if start < 0 || start >= end || end as u64 > s.project.duration_frames {
        return Err("Keep the shot inside the project with at least one frame".into());
    }
    let ids = s.selected_ids.clone();
    let transition = a["transition"].as_str().unwrap_or("focus_in");
    let target = a["effect_layer_id"]
        .as_str()
        .unwrap_or(ids.first().ok_or("Choose at least one visual layer")?);
    let group = a["group_name"].as_str().map(str::trim);
    if group.is_some_and(|g| g.is_empty() || g.len() > 256 || ids.len() < 2) {
        return Err("Group at least two sibling layers under a short name".into());
    }
    let mut positions = Vec::new();
    for (index, l) in s
        .active_layers()
        .iter()
        .enumerate()
        .filter(|(_, l)| ids.contains(&l.id))
    {
        if !visual(l) || s.frame(l.start_sec) > start || s.frame(l.end_sec) < end {
            return Err(format!("{} must be a visual layer covering the shot. Use layer_cut to reposition it first.",l.name));
        }
        positions.push(index);
    }
    if group.is_some() && positions.windows(2).any(|pair| pair[1] != pair[0] + 1) {
        return Err("Group adjacent layers only to preserve stacking order".into());
    }
    if !ids.iter().any(|id| id == target)
        || (transition == "clean" && a.get("effect_layer_id").is_some())
    {
        return Err("Choose an effect target inside a focus shot".into());
    }
    for id in &ids {
        s.select_siblings(vec![id.clone()])?;
        for (left, frame) in [(true, start), (false, end)] {
            let l = s.selected().ok_or("Layer missing")?;
            if s.frame(if left { l.start_sec } else { l.end_sec }) != frame {
                s.align_to_frame(left, false, frame);
                if let Some(error) = s.status.take() {
                    return Err(error);
                }
                // Each gesture records history locally. MCP saves only once.
                s.undo_stack.clear();
            }
        }
    }
    let mut check_frame = start + (end - start) / 2;
    let mut fx = Value::Null;
    if transition != "clean" {
        s.select_siblings(vec![target.into()])?;
        let l = s.selected().ok_or("Missing effect target")?;
        if end - start < 2 || !l.visible || l.is_group || l.kind == LayerKind::Group {
            return Err("Focus needs a visible individual layer and at least two frames".into());
        }
        if l.effects
            .iter()
            .any(|e| crate::motion_effects::key(e) == "boxblur")
        {
            return Err(
                "Existing boxblur preserved. Use clean and tune it with layer_effect_update".into(),
            );
        }
        let last = end - start - 1;
        let ramp = ((s.fps() * 0.2).round() as i64).clamp(1, (last / 3).max(1));
        let (first, second) = if transition == "focus_out" {
            check_frame = end - 1;
            ((last - ramp, 0.), (last, 0.32))
        } else {
            check_frame = start;
            ((0, 0.32), (ramp, 0.))
        };
        let args = json!({"effect_type":"boxblur","keyframes":{"strength":[
            {"frame":first.0,"value":first.1,"interpolation":"linear"},
            {"frame":second.0,"value":second.1,"interpolation":"linear"}
        ]}});
        let applied = effect_edit(s, &args, "layer_effect_add")?;
        fx = json!({"layer_id":target,"effect_id":applied["id"],"effect_type":"boxblur","enabled":applied["enabled"]});
    }
    s.select_siblings(ids.clone())?;
    let mut group_id = None;
    if let Some(name) = group {
        if !s.create_group_from_selection(Default::default()) {
            return Err("Cannot group selection".into());
        }
        let group = s.selected_mut().ok_or("Missing group")?;
        group.name = name.into();
        group_id = Some(group.id.clone());
    }
    if a["marker"] == true && !s.markers.iter().any(|&t| s.frame(t) == start) {
        s.markers.push(start as f32 / s.fps());
        s.markers.sort_by(f32::total_cmp);
    }
    Ok(
        json!({"project_id":s.project.id,"layer_ids":ids,"group_id":group_id,"start_frame":start,
        "end_frame":end,"check_frame":check_frame,"effect":fx,
        "next_step":"Inspect project_preview at check_frame using compare_layer_id on the effect target. Review both sides of every cut."}),
    )
}

#[derive(Default)]
struct Review {
    ranges: Vec<(i64, i64)>,
    fx_count: usize,
    rows: Vec<Value>,
}

impl Review {
    fn scan(&mut self, s: &EditorState, list: &[Layer], parent: (i64, i64), details: bool) {
        for l in list.iter().filter(|l| l.visible && visual(l)) {
            let start = s.frame(l.start_sec).max(parent.0);
            let end = s.frame(l.end_sec).min(parent.1);
            if end <= start {
                continue;
            }
            if l.is_group {
                self.scan(s, &l.children, (start, end), details);
            } else {
                self.ranges.push((start, end));
            }
            let enabled = l
                .effects
                .iter()
                .filter(|e| {
                    e.enabled && e.strength > 0. && supported(crate::motion_effects::key(e))
                })
                .count();
            self.fx_count += enabled;
            if details {
                self.rows.push(
                    json!({"layer_id":l.id,"name":l.name,"start_frame":start,"end_frame":end,
                    "group":l.is_group,"supported_effects":enabled,"effect_count":l.effects.len()}),
                );
            }
        }
    }
}

pub(super) fn review(s: &EditorState, details: bool) -> Value {
    let duration = s.project.duration_frames as i64;
    let mut review = Review::default();
    review.scan(s, &s.layers, (0, duration), details);
    review.ranges.sort_unstable();
    let mut cursor = 0;
    let mut gaps = Vec::new();
    let mut starts = Vec::new();
    for &(start, end) in &review.ranges {
        if start > cursor {
            gaps.push([cursor, start]);
        }
        cursor = cursor.max(end);
        if starts.last() != Some(&start) {
            starts.push(start);
        }
    }
    if cursor < duration {
        gaps.push([cursor, duration])
    }
    let mut hints = Vec::new();
    if review.fx_count == 0 {
        hints.push("No enabled preview-supported FX found on visible visuals. For motion, choose an effect via effect_list and layer_effect_add or use scene_cut with focus_in.");
    }
    if review.ranges.len() > 1 && review.ranges.first() == review.ranges.last() {
        hints.push("All visual layers share one interval. For a sequence, trim each shot to its beats with scene_cut. Leave shared backgrounds and continuous audio alone.");
    }
    if !gaps.is_empty() {
        hints.push("Check the uncovered frame ranges for unintended gaps.");
    }
    let mut v = json!({"project_id":s.project.id,"visual_layers":review.ranges.len(),
        "supported_effects":review.fx_count,"distinct_starts":starts.len(),"hints":hints});
    if details {
        v["layers"] = Value::Array(review.rows);
        v["start_frames"] = json!(starts);
        v["uncovered_ranges"] = json!(gaps);
        v["markers"] = json!(s.markers.iter().map(|&t| s.frame(t)).collect::<Vec<_>>());
    }
    v
}
