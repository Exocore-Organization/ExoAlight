use super::*;

fn tool(name: &str, description: &str, required: &[&str], properties: Value) -> Value {
    json!({"name":name, "description":description,"inputSchema":{"type":"object","additionalProperties":false,"required":required,"properties":properties}})
}

pub(super) fn extra() -> Vec<Value> {
    let string = json!({"type":"string"});
    let flag = json!({"type":"boolean"});
    let object = json!({"type":"object"});
    let index = json!({"type":"integer","minimum":0});
    let ids = json!({"type":"array","items":string,"uniqueItems":true,"minItems":1});
    let layer = json!({"layer_id":string});
    let dimensions = json!({"title":{"type":"string","minLength":1},"width":{"type":"integer","minimum":64,"maximum":8192},"height":{"type":"integer","minimum":64,"maximum":8192},"fps":{"type":"integer","minimum":1,"maximum":240}});
    let mut settings = dimensions.clone();
    let mut creation = dimensions;
    creation["draft"] = flag.clone();
    settings["duration_frames"] = json!({"type":"integer","minimum":1});
    let sort = json!({"type":"string","enum":["date","name","fps"]});
    let strength = json!({"type":"number","minimum":0,"maximum":1});
    vec![
        tool("home_get","List Home pages, project library, active ID and latest UI report. Filter titles and sort results.",&[],json!({"query":string,"sort":sort})),
        tool("home_navigate","Show a Home page in connected editors. Optional search, library section, settings, appearance and creation dialog.",&["page"],json!({
            "page":{"type":"string","enum":["home","projects","templates","tutorials"]},"search":string,"sort":sort,
            "section":{"type":"string","enum":["projects","templates","elements","trash"]},"theme":{"type":"string","enum":["system","dark","light"]},
            "reduce_motion":flag,"lesson":{"type":"integer","minimum":1,"maximum":crate::app::LESSONS.len()},"settings_open":flag,"create_dialog":flag,"low_quality_preview":flag,"sidebar_open":flag
        })),
        tool("project_manage","Rename or duplicate one project, or move selected IDs to Trash or restore them. Returns the updated library, including trash. Rename requires title.",&["action","ids"],json!({"action":{"type":"string","enum":["rename","duplicate","trash","restore"]},"ids":ids,"title":string})),
        tool("project_list","List projects in descending update order and identify the active project.",&[],json!({})),
        tool("project_create","Create and activate a 16-second project. Set draft to true to hide it until its first layer or media is saved.",&["title","width","height","fps"],creation),
        tool("project_open","Activate the library project by ID from project_list.",&["id"],json!({"id":string})),
        tool("project_duplicate","Copy the active project to a new library ID and activate the copy.",&[],json!({"title":string})),
        tool("project_import","Import project_get JSON under a fresh ID and activate it. Embed images, video, audio and fonts using data URLs. External file paths are rejected.",&["project"],json!({"project":object})),
        tool("project_settings","Patch the active composition. Changing fps preserves duration in seconds unless duration_frames is given.",&[],settings),
        tool("editor_get","Read the active composition, markers in seconds, camera, presets, nested layer summaries and requested/observed UI.",&[],json!({})),
        tool("editor_view","Open the active project and control the editor UI. Use one layer_id or a sibling layer_ids selection. For Browser use tab=browser and optional effect_type.",&[],json!({
            "layer_id":string,"layer_ids":ids,"tab":{"type":"string","enum":["layer_actions","color_fill","border_shadow","blending","edit_shape","speed","audio","presets","effects","camera","transform","drawing","browser","info","add"]},
            "add_tab":{"type":"string","enum":["shape","object","audio","media","template"]},
            "inspector_open":flag,"zoom_pct":{"type":"integer","minimum":10,"maximum":800},"show_grid":flag,"stage_tools":flag,
            "camera_view":flag,"playing":flag,"looping":flag,"effect_id":string,"effect_type":string,"category":string,"search":string,"favorites_only":flag
        })),
        tool("layer_list","Return the nested timeline in display order, with layer IDs and effects.",&[],json!({})),
        tool("layer_get","Read all saved properties and keyframes of one layer, including a group child.",&["layer_id"],layer.clone()),
        tool("layer_move","Move within the current group to a zero-based final index. Index 0 is the top.",&["layer_id","index"],json!({"layer_id":string,"index":index})),
        tool("layer_group","Group sibling layers and return the new group. The default mode is normal.",&["layer_ids"],json!({"layer_ids":ids,"mode":{"type":"string","enum":["normal","mask","exclude"]}})),
        tool("layer_ungroup","Dissolve a group and return its children to the parent timeline.",&["layer_id"],layer.clone()),
        tool("layer_parent","Bind to a controller. Use parent_id=null to detach. Cycles are rejected.",&["layer_id","parent_id"],json!({"layer_id":string,"parent_id":{"type":["string","null"]},"locked":flag})),
        tool("layer_align","Align selected siblings or distribute at least three layers.",&["layer_ids","alignment"],json!({"layer_ids":ids,"alignment":{"type":"string","enum":["left","center_h","right","top","center_v","bottom","distribute_h","distribute_v"]}})),
        tool("layer_timing","Apply the editor timing command to sibling layers.",&["layer_ids","action"],json!({"layer_ids":ids,"action":{"type":"string","enum":["trim_to_playhead","move_to_playhead","align_start","sequence","align_end"]}})),
        tool("layer_preset_save","Save selected layers to the project's layer presets.",&["layer_ids"],json!({"layer_ids":ids})),
        tool("layer_preset_apply","Apply a layer style preset by zero-based index from editor_get.",&["index","layer_ids"],json!({"index":index,"layer_ids":ids})),
        tool("image_add","Embed a PNG, JPEG, WebP or BMP as a media layer. Use a base64 image data URL, up to 20 MiB decoded.",&["data_url","name"],json!({"name":string,"data_url":string})),
        tool("media_action","Apply a media layer command. For clipping, place the source above a stencil. save_element keeps the original project active.",&["layer_id","action"],json!({"layer_id":string,"action":{"type":"string","enum":["flip_x","flip_y","fit","fill","stretch","clip","outline","save_element"]}})),
        tool("font_add","Embed a TTF or OTF font up to 12 MiB and apply it to a text layer. Use data:font/ttf;base64,... or data:font/otf;base64,...",&["name","layer_id","data_url"],json!({"name":string,"layer_id":string,"data_url":string})),
        tool("project_export","Start an MP4, GIF or editable ZIP export of the current snapshot. The original dimensions are used unless a width is supplied. Poll export_status on this server.",&["format"],json!({"format":{"type":"string","enum":["zip","mp4","gif"]},"width":{"type":"integer","minimum":1,"maximum":8192}})),
        tool("export_status","Poll a project_export id. Progress 100 includes the saved path and byte count.",&["id"],json!({"id":string})),
        tool("project_archive_import","Open a portable project ZIP or ExoAlight XML as a new project. Use a complete base64 data URL.",&["data_url"],json!({"data_url":string})),
        tool("audio_extract","Extract the selected MP4’s original AAC to a separate synchronized layer and mute the source clip.",&["layer_id"],layer.clone()),
        tool("video_add","Add an embedded MP4 at the playhead, with sound if available. Use data:video/mp4;base64,..., up to 20 MiB.",&["data_url","name"],json!({"name":string,"data_url":string})),
        tool("audio_add","Add an embedded AAC M4A or MP3 soundtrack at frame or the playhead. Send data:audio/mp4;base64,... or data:audio/mpeg;base64,..., up to 20 MiB. Use frame 0 for a whole song.",&["data_url","name"],json!({"name":string,"data_url":string,"frame":index})),
        tool("timeline_markers","Replace all markers with project frame numbers. Use an empty array to clear.",&["frames"],json!({"frames":{"type":"array","items":index,"uniqueItems":true}})),
        tool("camera_settings","Patch global camera, depth and fog options. Fog settings require RGB color, near and far distances.",&[],json!({
            "fov":{"type":"number","minimum":1,"maximum":179},"camera_distance":{"type":"number","minimum":1,"maximum":10000},
            "focus_blur":flag,"focus_distance":{"type":"number","minimum":0,"maximum":10000},"depth_of_field":{"type":"number","minimum":0,"maximum":10000},
            "blur_strength":{"type":"number","minimum":0,"maximum":100},"fog":flag,"fog_settings":object
        })),
        tool("effect_list","Search the bundled editor catalog by name, description or category ID. Includes project favorites and preview capability.",&[],json!({"query":string,"category":string,"favorites_only":flag})),
        tool("effect_get","Read a bundled effect's parameters, bounds, choices and preset codes. Optional layer_id sets preset timing.",&["effect_type"],json!({"effect_type":string,"layer_id":string})),
        tool("effect_favorite","Set a project favorite. Omit preset for standard settings.",&["effect_type","favorite"],json!({"effect_type":string,"preset":string,"favorite":flag})),
        tool("layer_effect_update","Patch one effect. Merge parameters and replace keyframes per parameter. Move with zero-based index.",&["layer_id","effect_id"],json!({"layer_id":string,"effect_id":string,"enabled":flag,"strength":strength,"index":index,"parameters":object,"keyframes":object})),
        tool("project_preview","Inspect the active composition as an MCP PNG image without seeking. Use before and after an edit. Optional project_id guards against a project switch. Defaults to the current frame and a 720px longest side.",&[],json!({"project_id":string,"frame":index,"max_size":{"type":"integer","minimum":64,"maximum":960}})),
        tool("frame_preview","Render one frame as a PNG data URL without moving the playhead. Defaults to current frame, at most 1024px on the longest side.",&[],json!({"frame":index,"max_size":{"type":"integer","minimum":64,"maximum":2048}})),
    ]
}

// Reject malformed requests before accessing the shared project.
pub(super) fn validate(schema: &Value, value: &Value, name: &str) -> Result<(), String> {
    let bad = || format!("invalid {name}, expected {schema}");
    match schema["type"].as_str() {
        Some("object") => {
            let map = value.as_object().ok_or_else(bad)?;
            for k in schema["required"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if !map.contains_key(k) {
                    return Err(format!("{k} is required"));
                }
            }
            for (k, v) in map {
                if let Some(spec) = schema["properties"].get(k) {
                    validate(spec, v, k)?
                } else if schema["additionalProperties"] == false {
                    return Err(format!("unknown argument {k}"));
                }
            }
        }
        Some("string")
            if value
                .as_str()
                .is_none_or(|v| v.len() < (schema["minLength"].as_u64().unwrap_or(0) as usize)) =>
        {
            return Err(bad())
        }
        Some("boolean") if !value.is_boolean() => return Err(bad()),
        Some("integer" | "number") => {
            let n = value.as_f64().ok_or_else(bad)?;
            if (schema["type"] == "integer" && !value.is_i64() && !value.is_u64())
                || schema["minimum"].as_f64().is_some_and(|m| n < m)
                || schema["maximum"].as_f64().is_some_and(|m| n > m)
            {
                return Err(bad());
            }
        }
        Some("array") => {
            let a = value.as_array().ok_or_else(bad)?;
            if a.len() < schema["minItems"].as_u64().unwrap_or(0) as usize
                || schema["maxItems"]
                    .as_u64()
                    .is_some_and(|m| a.len() as u64 > m)
            {
                return Err(bad());
            }
            let mut seen = std::collections::HashSet::new();
            for item in a {
                validate(&schema["items"], item, name)?;
                if schema["uniqueItems"] == true && !seen.insert(item) {
                    return Err(bad());
                }
            }
        }
        None if schema["type"].is_array() && !(value.is_string() || value.is_null()) => {
            return Err(bad())
        }
        _ => {}
    }
    if schema["enum"]
        .as_array()
        .is_some_and(|a| !a.contains(value))
    {
        return Err(bad());
    }
    Ok(())
}
