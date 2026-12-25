//! A custom typeface belongs to the project. Only the selected project's
//! fonts are registered, so opening more projects does not grow the atlas.
use crate::state::{EditorState, LayerKind};
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui::{self, FontData, FontFamily, FontId};
use exoalight_shared::project::Project;
use std::sync::mpsc;

const KEY: &str = "exoalign.fonts";
pub(crate) const MAX: usize = 12 * 1024 * 1024;
pub(crate) const TOTAL: usize = 16 * 1024 * 1024;
type Selection = Result<Option<(String, Vec<u8>)>, String>;
#[derive(Default)]
pub(crate) struct Picker(Option<(String, mpsc::Receiver<Selection>)>);
impl Picker {
    pub(crate) fn busy(&self) -> bool {
        self.0.is_some()
    }
    pub(crate) fn open(&mut self, ctx: &egui::Context, layer_id: String) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.0 = Some((layer_id, rx));
        let ctx = ctx.clone();
        let done = move |result| {
            let _ = tx.send(result);
            ctx.request_repaint()
        };
        std::thread::spawn(move || {
            let read = || -> Selection {
                use std::io::Read;
                #[cfg(target_os = "android")]
                let selected = crate::android::pick("font", false)?;
                #[cfg(target_os = "android")]
                let Some(path) = selected.first().map(|file| &file.path) else {
                    return Ok(None);
                };
                #[cfg(not(target_os = "android"))]
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("Font", &["ttf", "otf"])
                    .pick_file()
                else {
                    return Ok(None);
                };
                let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
                if !file
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= MAX as u64)
                {
                    return Err("Choose a TTF or OTF up to 12 MiB".into());
                }
                let mut bytes = Vec::new();
                file.take(MAX as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                Ok(Some((
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string(),
                    bytes,
                )))
            };
            done(read())
        });
    }
}

fn family(name: &str) -> FontFamily {
    FontFamily::Name(format!("project/{name}").into())
}
pub fn names(p: &Project) -> Vec<String> {
    p.metadata
        .get(KEY)
        .and_then(|m| m.as_object())
        .map_or_else(Vec::new, |m| m.keys().cloned().collect())
}
pub fn font(ctx: &egui::Context, name: &str, size: f32) -> Option<FontId> {
    let family = family(name);
    ctx.fonts(|fonts| fonts.families().contains(&family))
        .then(|| FontId::new(size, family))
}
pub(crate) fn check(bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() > MAX {
        return Err("Choose a TTF or OTF up to 12 MiB".into());
    }
    let face = ttf_parser::Face::parse(bytes, 0)
        .map_err(|_| "Invalid or unsupported font. Choose TTF or OTF.")?;
    if face.number_of_glyphs() < 2 || face.tables().cmap.is_none() {
        return Err("This font has no usable character map".into());
    }
    Ok(())
}

pub fn add(
    s: &mut EditorState,
    name: &str,
    bytes: Vec<u8>,
    layer_id: &str,
) -> Result<String, String> {
    check(&bytes)?;
    let base = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(72)
        .collect::<String>();
    let base = if base.is_empty() {
        "Uploaded font"
    } else {
        &base
    };
    let mime = if bytes.starts_with(b"OTTO") {
        "otf"
    } else {
        "ttf"
    };
    let mut url = format!("data:font/{mime};base64,");
    STANDARD.encode_string(bytes, &mut url);
    let map = s.project.metadata.get(KEY).and_then(|m| m.as_object());
    let mut label = base.to_owned();
    if let Some(map) = map {
        if let Some((name, _)) = map.iter().find(|(_, v)| v.as_str() == Some(&url)) {
            label = name.clone();
        } else {
            let used = map
                .values()
                .filter_map(|v| v.as_str())
                .map(str::len)
                .sum::<usize>();
            if map.len() >= 32 || used + url.len() > TOTAL.div_ceil(3) * 4 {
                return Err("This project has reached the custom font limit".into());
            }
            let mut n = 2;
            while map.contains_key(&label) {
                label = format!("{base} ({n})");
                n += 1;
            }
        }
    }
    if !s
        .selected()
        .is_some_and(|l| l.id == layer_id && l.kind == LayerKind::Text)
    {
        return Err("Select the text layer again to import a font".into());
    }
    if s.project.metadata.get(KEY).is_some_and(|v| !v.is_object()) {
        return Err("Cannot overwrite malformed font data".into());
    }
    s.record_history();
    let fonts = s
        .project
        .metadata
        .entry(KEY.into())
        .or_insert_with(|| serde_json::json!({}));
    fonts[&label] = url.into();
    s.selected_mut().unwrap().custom_font = Some(label.clone());
    s.dirty = true;
    Ok(label)
}

pub fn install(ctx: &egui::Context, p: &Project) -> Result<(), String> {
    let flag = egui::Id::unique("exoalign-project-fonts");
    let map = p.metadata.get(KEY).and_then(|v| v.as_object());
    if map.is_none_or(|m| m.is_empty()) && !ctx.data(|d| d.get_temp::<bool>(flag).unwrap_or(false))
    {
        return Ok(());
    }
    let mut definitions = crate::theme::definitions();
    let mut total = 0;
    let mut invalid = false;
    let mut added = false;
    if let Some(map) = map {
        for (name, url) in map.iter().take(32) {
            let Some(raw) = url.as_str().and_then(|s| {
                s.strip_prefix("data:font/ttf;base64,")
                    .or_else(|| s.strip_prefix("data:font/otf;base64,"))
            }) else {
                invalid = true;
                continue;
            };
            if name.len() > 320
                || raw.len() > MAX.div_ceil(3) * 4
                || total + raw.len() > TOTAL.div_ceil(3) * 4
            {
                invalid = true;
                continue;
            }
            total += raw.len();
            let Ok(bytes) = STANDARD.decode(raw) else {
                invalid = true;
                continue;
            };
            if check(&bytes).is_err() {
                invalid = true;
                continue;
            }
            let key = format!("custom/{name}");
            let mut fallbacks = definitions.families[&FontFamily::Proportional].clone();
            fallbacks.insert(0, key.clone());
            definitions
                .font_data
                .insert(key, FontData::from_owned(bytes).into());
            definitions.families.insert(family(name), fallbacks);
            added = true;
        }
        invalid |= map.len() > 32;
    }
    ctx.set_fonts(definitions);
    ctx.data_mut(|d| d.insert_temp(flag, added));
    if invalid {
        Err("A custom font was unreadable. Using bundled fonts where needed.".into())
    } else {
        Ok(())
    }
}

pub fn poll(ctx: &egui::Context, s: &mut EditorState) {
    let Some((id, rx)) = s.font_picker.0.take() else {
        return;
    };
    match rx.try_recv() {
        Err(mpsc::TryRecvError::Empty) => s.font_picker.0 = Some((id, rx)),
        Err(_) => s.status = Some("Font picker closed".into()),
        Ok(Ok(None)) => {}
        Ok(Ok(Some((name, bytes)))) => {
            let result = add(s, &name, bytes, &id).and_then(|name| {
                install(ctx, &s.project)?;
                Ok(name)
            });
            s.status = Some(match result {
                Ok(n) => format!("Applied {n}"),
                Err(e) => e,
            });
            ctx.request_repaint()
        }
        Ok(Err(msg)) => s.status = Some(msg),
    }
}
