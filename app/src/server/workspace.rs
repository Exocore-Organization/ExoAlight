//! MCP operations that use the same selection, timeline, effects and export logic as the UI.
use super::*;
use crate::inspector::effect_browser as browser;
use crate::state::{EditorState, Layer, LayerAlignment};
use base64::{engine::general_purpose::STANDARD, Engine};
use exoalight_shared::project::{Effect, Keyframe};

fn parse<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}
fn summary(p: &Project) -> Value {
    json!({"id":p.id,"title":p.title,"width":p.width,"height":p.height,"frame_rate":p.frame_rate,"duration_frames":p.duration_frames,"frame":p.metadata.get(PLAYHEAD_KEY).and_then(Value::as_u64).unwrap_or(0)})
}
fn tree(layers: &[Layer]) -> Vec<Value> {
    layers.iter().map(|l|json!({"id":l.id,"name":l.name,"kind":l.kind,"visible":l.visible,"start_sec":l.start_sec,"end_sec":l.end_sec,"parent_id":l.binding.as_ref().and_then(|b|b.parent_id.as_ref()),"children":tree(&l.children),"effects":l.effects.iter().map(|e|json!({"id":e.id,"key":crate::motion_effects::key(e),"enabled":e.enabled})).collect::<Vec<_>>() })).collect()
}
fn camera(s: &EditorState) -> Value {
    json!({"fov":s.fov,"camera_distance":s.camera_distance,"focus_blur":s.focus_blur,"focus_distance":s.focus_distance,"depth_of_field":s.depth_of_field,"blur_strength":s.blur_strength,"fog":s.fog,"fog_settings":s.fog_settings})
}

pub(super) fn embedded_only(p: &Project) -> Result<(), String> {
    fn check(v: &Value) -> bool {
        match v {
            Value::Array(a) => a.iter().all(check),
            Value::Object(o) => o.iter().all(|(k, v)| match k.as_str() {
                "source" | "fill_media_source" => {
                    v.is_null()
                        || v.as_str().is_some_and(|s| {
                            s.starts_with("data:image/")
                                || (k == "fill_media_source" && s.starts_with("builtin:"))
                        })
                }
                _ => check(v),
            }),
            _ => true,
        }
    }
    if p.media.iter().any(|m| match m.kind {
        exoalight_shared::project::MediaKind::Video => {
            !crate::media::embedded(&m.uri) && !m.uri.starts_with("data:image/")
        }
        exoalight_shared::project::MediaKind::Audio => !crate::audio::embedded(&m.uri),
        exoalight_shared::project::MediaKind::Generated
            if m.uri.starts_with("generated://") || m.uri.starts_with("builtin:") =>
        {
            false
        }
        _ => !m.uri.starts_with("data:image/"),
    }) || !p.metadata.values().all(check)
    {
        return Err(
            "Embed images, video and audio as data URLs before importing or previewing.".into(),
        );
    }
    Ok(())
}

fn editor(p: Project) -> Result<EditorState, String> {
    let s = EditorState::new(p, None);
    if let Some(error) = &s.status {
        return Err(error.clone());
    }
    Ok(s)
}

fn save(mut s: EditorState) -> Result<(), String> {
    let duration = s.project.duration_frames;
    let unchanged = (s.duration_sec - duration as f32 / s.fps()).abs() < 0.0001;
    s.set_group_path(vec![]);
    // Preserve the editor's short f32 representation across MCP calls. Direct
    // to_value widens 0.65_f32 to 0.6499999761581421 in unrelated keyframes.
    let layers = serde_json::to_vec(&s.layers)
        .and_then(|bytes| serde_json::from_slice(&bytes))
        .map_err(|e| e.to_string())?;
    s.sync_project_with_layers(layers)?;
    if unchanged {
        s.project.duration_frames = duration;
    }
    store_project(&s.project)
}

fn project_settings(a: &Value) -> Result<Value, String> {
    if a.as_object().unwrap().is_empty() {
        return Err("provide at least one project setting".into());
    }
    let mut p = active_project()?;
    if let Some(title) = a["title"].as_str() {
        if title.trim().is_empty() {
            return Err("empty title".into());
        }
        p.title = title.trim().into();
    }
    if let Some(n) = a["width"].as_u64() {
        p.width = n as u32
    }
    if let Some(n) = a["height"].as_u64() {
        p.height = n as u32
    }
    if let Some(n) = a["fps"].as_u64() {
        let ratio = n as f64 * p.frame_rate.denominator as f64 / p.frame_rate.numerator as f64;
        p.duration_frames = (p.duration_frames as f64 * ratio).round().max(1.) as u64;
        p.frame_rate = FrameRate {
            numerator: n as u32,
            denominator: 1,
        };
    }
    if let Some(n) = a["duration_frames"].as_u64() {
        p.duration_frames = n
    }
    if let Some(frame) = p.metadata.get_mut(PLAYHEAD_KEY) {
        *frame = json!(frame.as_u64().unwrap_or(0).min(p.duration_frames))
    }
    store_project(&p)?;
    Ok(summary(&p))
}

fn preview(a: &Value, image: bool) -> Result<Value, String> {
    let mut p = active_project()?;
    if a["project_id"].as_str().is_some_and(|id| id != p.id) {
        return Err("Active project changed. Read editor_get before previewing.".into());
    }
    embedded_only(&p)?;
    let current = p
        .metadata
        .get(PLAYHEAD_KEY)
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let frame = a["frame"].as_u64().unwrap_or_else(|| {
        // The editor can park at the exclusive end, one past the last image.
        current.min(p.duration_frames.saturating_sub(1))
    });
    if frame >= p.duration_frames {
        return Err("frame outside project, use 0 through duration_frames - 1".into());
    }
    p.metadata.insert(PLAYHEAD_KEY.into(), frame.into());
    let limit = a["max_size"]
        .as_u64()
        .unwrap_or(if image { 720 } else { 1024 });
    let scale = (limit as f64 / p.width.max(p.height) as f64).min(1.);
    p.width = (p.width as f64 * scale).round().max(1.) as u32;
    p.height = (p.height as f64 * scale).round().max(1.) as u32;
    let mut result = json!({"frame":frame,"width":p.width,"height":p.height});
    if image {
        result["project_id"] = json!(p.id);
    }
    let bytes = crate::export::preview_png(p)?;
    if image {
        result["image"] = json!({"type":"image","mimeType":"image/png"});
        result["image"]["data"] = Value::String(STANDARD.encode(bytes));
    } else {
        let mut url = String::from("data:image/png;base64,");
        STANDARD.encode_string(bytes, &mut url);
        result["data_url"] = Value::String(url);
    }
    Ok(result)
}

fn home(a: &Value) -> Result<Value, String> {
    let mut result = list_projects()?;
    let rows = result["projects"].as_array_mut().unwrap();
    let query = a["query"].as_str().unwrap_or("").to_lowercase();
    rows.retain(|r| {
        r["title"]
            .as_str()
            .unwrap_or("")
            .to_lowercase()
            .contains(&query)
    });
    match a["sort"].as_str() {
        Some("name") => {
            rows.sort_by_cached_key(|r| r["title"].as_str().unwrap_or("").to_lowercase())
        }
        Some("fps") => rows.sort_by_key(|r| std::cmp::Reverse(crate::app::project_fps(r))),
        _ => (),
    }
    result["templates"] = json!(crate::app::TEMPLATES);
    result["lessons"] = json!(crate::app::LESSONS);
    result["tutorials"] = json!(crate::app::TUTORIALS);
    result["pages"] = json!(["home", "projects", "templates", "tutorials", "editor"]);
    result["ui"] = view::status();
    Ok(result)
}

pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    let p = match name {
        "project_list" => return list_projects(),
        "export_status" => return exports::status(a["id"].as_str().unwrap()),
        "project_export" => {
            let mut p = active_project()?;
            let format = a["format"].as_str().unwrap();
            if let Some(width) = a["width"].as_u64().filter(|_| format != "zip") {
                let h = (u64::from(p.height) * width).div_ceil(u64::from(p.width.max(1)));
                if h > 8192 {
                    return Err("The scaled output exceeds 8192 pixels".into());
                }
                p.height = h.max(1) as u32;
                p.width = width as u32;
            }
            return exports::submit(p, format);
        }
        "project_archive_import" => {
            let url = a["data_url"].as_str().unwrap();
            let raw = url
                .strip_prefix("data:application/zip;base64,")
                .or_else(|| url.strip_prefix("data:application/xml;base64,"))
                .ok_or("Expected a base64 ZIP or XML file")?;
            let data = STANDARD.decode(raw).map_err(|e| e.to_string())?;
            let mut p = crate::archive::read(&data)?;
            if data.starts_with(b"PK\x03\x04") {
                p.metadata
                    .insert(crate::archive::UNPACK.into(), true.into());
            }
            embedded_only(&p)?;
            import_project(editor(p)?.project)?
        }
        "project_manage" => return library::manage(a),
        "home_get" => return home(a),
        "home_navigate" => return Ok(view::send(a.clone(), None)),
        "project_settings" => return project_settings(a),
        "project_create" => create_project(a)?,
        "project_open" => {
            let id = a["id"].as_str().unwrap();
            let p = active_project()?;
            if p.id == id {
                p
            } else {
                open_project_from_library(id)?
            }
        }
        "project_import" => {
            let p: Project = parse(&a["project"])?;
            embedded_only(&p)?;
            let s = editor(p)?;
            import_project(s.project)?
        }
        "project_duplicate" => {
            let mut p = active_project()?;
            p.title = a["title"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{} Copy", p.title));
            if p.title.trim().is_empty() {
                return Err("empty title".into());
            }
            import_project(p)?
        }
        "frame_preview" | "project_preview" => return preview(a, name == "project_preview"),
        _ => return edit(name, a),
    };
    view::send(json!({"page":"editor"}), Some(&p.id));
    Ok(summary(&p))
}

fn edit(name: &str, a: &Value) -> Result<Value, String> {
    let mut s = editor(active_project()?)?;
    let id = a["layer_id"].as_str().unwrap_or("");
    if a.get("layer_id").is_some() && a.get("layer_ids").is_some() {
        return Err("choose layer_id or layer_ids".into());
    }
    if a.get("layer_id").is_some() {
        s.select_siblings(vec![id.into()])?
    }
    if a.get("layer_ids").is_some() {
        s.select_siblings(parse(&a["layer_ids"])?)?
    }
    let index = a["index"].as_u64().unwrap_or(0) as usize;
    let result = match name {
        "editor_get" => {
            let audio_tracks=s.project.tracks.iter().filter(|t|t.kind==exoalight_shared::project::TrackKind::Audio)
                .map(|t|json!({"layer_id":t.id,"name":t.name,"muted":t.muted,"hidden":t.hidden,"clips":t.clips})).collect::<Vec<_>>();
            return Ok(
                json!({"project":summary(&s.project),"layers":tree(&s.layers),"audio_tracks":audio_tracks,"fonts":crate::fonts::names(&s.project),"markers_sec":s.markers,"camera":camera(&s),"presets":s.layer_presets.iter().map(|p|&p.name).collect::<Vec<_>>(),"ui":view::status()}),
            );
        }
        "editor_view" => {
            if let Some(key) = a["effect_type"].as_str() {
                definition(&s, key)?;
            }
            if let Some(eid) = a["effect_id"].as_str() {
                if !s
                    .selected()
                    .is_some_and(|l| l.effects.iter().any(|e| e.id == eid))
                {
                    return Err("effect_id requires the owning layer_id".into());
                }
            }
            let mut req = a.clone();
            req["page"] = json!("editor");
            return Ok(view::send(req, Some(&s.project.id)));
        }
        "layer_list" => return Ok(json!({"layers":tree(&s.layers)})),
        "layer_get" => return Ok(json!(s.selected())),
        "layer_move" => {
            let from = s.active_layers().iter().position(|l| l.id == id).unwrap();
            if index >= s.active_layers().len() {
                return Err("index outside sibling list".into());
            }
            s.reorder_active_layer(id, index + usize::from(index > from));
            json!({"layer_id":id,"index":index})
        }
        "layer_group" => {
            let mode = if a.get("mode").is_some() {
                parse(&a["mode"])?
            } else {
                Default::default()
            };
            if !s.create_group_from_selection(mode) {
                return Err("cannot group selection".into());
            }
            json!(s.selected())
        }
        "layer_ungroup" => {
            if !s.ungroup_selected() {
                return Err("select a group to ungroup".into());
            }
            json!({"layers":tree(s.active_layers())})
        }
        "layer_parent" => {
            if !s.bind_selected(
                a["parent_id"].as_str(),
                a["locked"].as_bool().unwrap_or(false),
            ) {
                return Err(s.status.unwrap_or("invalid parent".into()));
            }
            json!(s.selected())
        }
        "layer_align" => {
            let align = parse(&a["alignment"])?;
            let min = if matches!(
                align,
                LayerAlignment::DistributeH | LayerAlignment::DistributeV
            ) {
                3
            } else {
                2
            };
            if s.selected_ids.len() < min {
                return Err(format!("select at least {min} layers"));
            }
            s.align_selected(align);
            json!({"layer_ids":s.selected_ids})
        }
        "layer_timing" => {
            s.apply_multi_timing(parse(&a["action"])?);
            json!({"layers":tree(s.active_layers())})
        }
        "layer_preset_save" => {
            s.save_selected_preset();
            json!({"index":s.layer_presets.len()-1,"name":s.layer_presets.last().unwrap().name})
        }
        "layer_preset_apply" => {
            if s.layer_presets
                .get(index)
                .is_none_or(|p| p.layers.is_empty())
            {
                return Err("missing or empty preset".into());
            }
            s.apply_layer_preset(index);
            json!({"layer_ids":s.selected_ids})
        }
        "layer_delete" => {
            let result = json!({"deleted":s.selected(),"project_id":s.project.id});
            s.delete_selected_layers();
            result
        }
        "layer_duplicate" | "layer_split" => {
            let from = s.active_layers().iter().position(|l| l.id == id).unwrap();
            if name == "layer_duplicate" {
                s.duplicate_selected_layers()
            } else {
                let old = s.playhead_sec;
                if let Some(n) = a["frame"].as_u64() {
                    s.playhead_sec = n as f32 / s.fps()
                }
                s.split_at_playhead();
                s.playhead_sec = old;
                if s.selected_layer.as_deref() == Some(id) {
                    return Err("split point must be inside this layer".into());
                }
            }
            let added = s.selected_layer.clone().unwrap();
            s.reorder_active_layer(&added, from + 2);
            if name == "layer_duplicate" {
                json!(s.selected())
            } else {
                json!({"left":s.active_layers()[from],"right":s.selected()})
            }
        }
        "media_action" => {
            let op = a["action"].as_str().unwrap();
            if op == "save_element" {
                let l = s.selected().ok_or("Select a layer")?;
                return exports::element_locked(crate::app::element(&s.project, l)?);
            }
            crate::media_actions::apply(&mut s, op)?;
            json!({"layer_id":s.selected_layer})
        }
        "font_add" => {
            let url = a["data_url"].as_str().unwrap();
            let payload = url
                .strip_prefix("data:font/ttf;base64,")
                .or_else(|| url.strip_prefix("data:font/otf;base64,"))
                .ok_or("Use a TTF or OTF data URL")?;
            if payload.len() > 16 * 1024 * 1024 {
                return Err("Choose a font up to 12 MiB".into());
            }
            let bytes = STANDARD.decode(payload).map_err(|e| e.to_string())?;
            let font = crate::fonts::add(&mut s, a["name"].as_str().unwrap(), bytes, id)?;
            json!({"layer_id":id,"font":font})
        }
        "audio_extract" => json!({"layer_id":crate::audio::extract(&mut s)?}),
        "audio_add" => {
            let frame = a["frame"]
                .as_u64()
                .unwrap_or_else(|| (s.playhead_sec * s.fps()).round() as u64);
            let data = crate::audio::bytes(a["data_url"].as_str().unwrap())?;
            let layer_id = crate::audio::insert(&mut s, a["name"].as_str().unwrap(), data, frame)?;
            json!({"layer_id":layer_id})
        }
        "image_add" | "video_add" => {
            let url = a["data_url"].as_str().ok_or("missing data URL")?;
            if (name == "video_add" && !crate::media::embedded(url))
                || (name == "image_add" && !url.starts_with("data:image/"))
            {
                return Err("Provide the corresponding base64 image or MP4 data URL".into());
            }
            let asset =
                crate::media::Asset::from_url(a["name"].as_str().ok_or("missing name")?, url)?;
            let id = asset.insert(&eframe::egui::Context::default(), &mut s)?;
            json!({"layer_id":id})
        }
        "timeline_markers" => {
            let mut frames: Vec<u64> = parse(&a["frames"])?;
            frames.sort_unstable();
            if frames
                .last()
                .is_some_and(|f| *f > s.project.duration_frames)
            {
                return Err("marker outside project".into());
            }
            s.markers = frames.iter().map(|f| *f as f32 / s.fps()).collect();
            json!({"frames":frames})
        }
        "camera_settings" => {
            macro_rules! patch {($($field:ident),*)=>{$(if let Some(v)=a.get(stringify!($field)){s.$field=parse(v)?;})*}}
            patch!(
                fov,
                camera_distance,
                focus_blur,
                focus_distance,
                depth_of_field,
                blur_strength,
                fog,
                fog_settings
            );
            let f = &s.fog_settings;
            if f.near < 0. || f.far < f.near + 1. || f.far > 10000. {
                return Err("fog requires 0 <= near < far <= 10000".into());
            }
            camera(&s)
        }
        "effect_list" | "effect_get" => return effect_info(&s, a, name),
        "effect_favorite" | "layer_effect_add" | "layer_effect_update" | "layer_effect_remove" => {
            effect_edit(&mut s, a, name)?
        }
        _ => return Err(format!("unknown tool: {name}")),
    };
    save(s)?;
    Ok(result)
}

fn definition<'a>(s: &'a EditorState, key: &str) -> Result<&'a EffectDefinition, String> {
    s.effect_catalog
        .as_ref()
        .and_then(|c| c.get(key.strip_prefix("absent.").unwrap_or(key)))
        .ok_or_else(|| format!("unknown effect: {key}"))
}
fn supported(key: &str) -> bool {
    matches!(
        key,
        "boxblur"
            | "fade"
            | "pyramid"
            | "flip"
            | "bumpmap"
            | "brightnesscontrast"
            | "scaleassist"
            | "parenthelper"
            | "particles"
            | "turbulentdisplace"
            | "exposure"
            | "invert"
            | "saturationvibrance"
            | "hueshift"
            | "posterize"
    )
}
fn effect_info(s: &EditorState, a: &Value, name: &str) -> Result<Value, String> {
    if name == "effect_get" {
        let d = definition(s, a["effect_type"].as_str().unwrap())?;
        let duration = s
            .selected()
            .map(|l| l.end_sec - l.start_sec)
            .unwrap_or(s.duration_sec);
        return Ok(
            json!({"key":d.key,"name":d.name,"description":d.description,"category":d.category,"preview_supported":supported(&d.key),"params":d.raw["params"],"presets":browser::presets(d,duration),"favorite":browser::favorite(s,&d.key,None)}),
        );
    }
    let catalog = s.effect_catalog.as_ref().ok_or("catalog unavailable")?;
    let rows:Vec<_>=catalog.search(a["query"].as_str().unwrap_or(""))
        .into_iter().filter(|d|a["category"].as_str().is_none_or(|cat|d.category==cat || d.also_in.iter().any(|x|x==cat)))
        .filter(|d|a["favorites_only"]!=true||browser::favorite(s,&d.key,None))
        .map(|d|json!({"key":d.key,"name":d.name,"category":d.category,"preview_supported":supported(&d.key),"favorite":browser::favorite(s,&d.key,None)})).collect();
    Ok(
        json!({"count":rows.len(),"categories":exoalight_shared::effects::CATEGORIES,"effects":rows}),
    )
}

fn param(d: &EffectDefinition, k: &str, v: &Value) -> Result<(), String> {
    let ok = match (d.key.as_str(), k) {
        ("pyramid", "orientX" | "orientY" | "orientZ") => {
            v.as_f64().is_some_and(|n| (-3600.0..=3600.).contains(&n))
        }
        ("pyramid", "precision") => v.as_f64().is_some_and(|n| (10.0..=120.).contains(&n)),
        ("pyramid", "squeeze") => v.as_f64().is_some_and(|n| (-0.95..=0.95).contains(&n)),
        ("parenthelper", "followPosition") => v.is_boolean(),
        _ => return d.validate_parameter(k, v).map_err(|e| e.to_string()),
    };
    if ok {
        Ok(())
    } else {
        Err(format!("invalid {k}"))
    }
}

fn effect_edit(s: &mut EditorState, a: &Value, name: &str) -> Result<Value, String> {
    let mut effect_id = a["effect_id"].as_str().unwrap_or("").to_owned();
    let duration = s
        .selected()
        .map(|l| l.end_sec - l.start_sec)
        .unwrap_or(s.duration_sec);
    if let Some(key) = a["effect_type"].as_str() {
        let d = definition(s, key)?;
        let code = a["preset"].as_str().unwrap_or("");
        let preset = browser::presets(d, duration)
            .into_iter()
            .find(|p| p.code == code)
            .ok_or("unknown preset code")?;
        let key = d.key.clone();
        if name == "effect_favorite" {
            if browser::favorite(s, &key, Some(code)) != (a["favorite"] == true) {
                browser::star(s, &key, code)
            }
            return Ok(json!({"key":key,"preset":code,"favorite":a["favorite"]}));
        }
        browser::apply(s, &key, &preset);
        effect_id = s.expanded_effect.clone().ok_or("could not apply effect")?;
    }
    let effects = &s.selected().ok_or("layer required")?.effects;
    let index = effects
        .iter()
        .position(|e| e.id == effect_id)
        .ok_or("effect not found")?;
    let mut e: Effect = effects[index].clone();
    if name == "layer_effect_remove" {
        s.selected_mut().unwrap().effects.remove(index);
        return Ok(json!(e));
    }
    let d = definition(s, crate::motion_effects::key(&e))?;
    if let Some(b) = a["enabled"].as_bool() {
        e.enabled = b
    }
    if let Some(n) = a["strength"].as_f64() {
        e.strength = n as f32
    }
    for (k, v) in a["parameters"].as_object().into_iter().flatten() {
        param(d, k, v)?;
        e.parameters.insert(k.clone(), v.clone());
    }
    for (k, keys) in a["keyframes"].as_object().into_iter().flatten() {
        let keys: Vec<Keyframe> = parse(keys)?;
        if keys.windows(2).any(|p| p[0].frame >= p[1].frame) {
            return Err("keyframe numbers must increase".into());
        }
        for key in &keys {
            if key.frame >= (duration * s.fps()).round().max(1.) as u64 {
                return Err("effect keyframe outside layer".into());
            }
            param(d, k, &key.value)?;
        }
        if keys.is_empty() {
            e.keyframes.remove(k);
        } else {
            e.keyframes.insert(k.clone(), keys);
        }
    }
    let dest = a["index"].as_u64().map_or(index, |i| i as usize);
    if dest >= effects.len() {
        return Err("effect index out of range".into());
    }
    let result = json!(e);
    let effects = &mut s.selected_mut().unwrap().effects;
    effects.remove(index);
    effects.insert(dest, e);
    Ok(result)
}
