//! One decoder per active video layer. Frame pixels are uploaded into a stable
//! texture so long clips do not grow egui's texture or undo storage per tick.
#[path = "video/native.rs"]
mod device;
pub(crate) use device::Decoder as PreviewDecoder;

use crate::state::{EditorState, Layer, LayerKind};
use eframe::egui;
use exoalight_shared::project::{MediaKind, MediaRef, TrackKind};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

#[derive(Clone)]
struct Input {
    uri: Arc<str>,
    size: [u32; 2],
    fps: f64,
}

impl Input {
    fn same(&self, other: &Self) -> bool {
        self.size == other.size && self.fps == other.fps && Arc::ptr_eq(&self.uri, &other.uri)
    }
}

struct Request {
    id: String,
    source: Input,
    original: [u32; 2],
    seconds: f64,
    speed: f32,
    playing: bool,
}

struct Slot {
    input: Input,
    decoder: Result<device::Decoder, String>,
    texture: Option<egui::TextureHandle>,
}

#[derive(Default)]
pub(crate) struct Videos {
    pub(crate) low_quality: bool,
    active: HashMap<String, Slot>,
}

// The gallery can show clips outside the playhead, and files the user has
// selected but hasn't inserted. Keep one transient decoder and only small
// textures. Never put these frames into the timeline or undo snapshots.
const POSTER_SIDE: u32 = 144;
const POSTER_LIMIT: usize = 48;

#[derive(Default)]
pub(super) struct Posters {
    ready: VecDeque<(String, Option<egui::TextureHandle>)>,
    pending: Option<PosterJob>,
}

struct PosterJob {
    request: Request,
    decoder: Option<device::Decoder>,
    started: std::time::Instant,
}

impl Posters {
    fn store(&mut self, id: String, texture: Option<egui::TextureHandle>) {
        // Cache failures too, so e.g. an unsupported codec isn't retried
        // every frame while the picker is open.
        self.ready.push_front((id, texture));
        self.ready.truncate(POSTER_LIMIT);
    }

    pub(super) fn lookup(
        &mut self,
        ctx: &egui::Context,
        media: &MediaRef,
        load: bool,
    ) -> Option<egui::TextureId> {
        if let Some(i) = self.ready.iter().position(|(id, _)| *id == media.id) {
            let item = self.ready.remove(i)?;
            let texture = item.1.as_ref().map(|t| t.id());
            self.ready.push_front(item);
            return texture;
        }
        if !load || self.pending.is_some() {
            return None;
        }
        let original = [media.width?, media.height?];
        super::validate_dimensions(original[0], original[1]).ok()?;
        let ratio = (POSTER_SIDE as f64 / f64::from(original[0].max(original[1]))).min(1.);
        let size = original.map(|side| (f64::from(side) * ratio).round().max(1.) as u32);
        let source = Input {
            uri: media.uri.clone(),
            size,
            fps: 30.,
        };
        let decoder = if media.kind == MediaKind::Video {
            match device::Decoder::new(&source, ctx, false) {
                Ok(d) => Some(d),
                Err(_) => {
                    self.store(media.id.clone(), None);
                    return None;
                }
            }
        } else {
            None
        };
        self.pending = Some(PosterJob {
            request: Request {
                id: media.id.clone(),
                source,
                original,
                seconds: (media.duration_ms.unwrap_or(0) as f64 / 10000.).min(0.15),
                speed: 1.,
                playing: false,
            },
            decoder,
            started: std::time::Instant::now(),
        });
        ctx.request_repaint();
        None
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context, visible: bool) {
        let Some(mut job) = self.pending.take() else {
            return;
        };
        if !visible {
            return;
        }
        let result = if let Some(decoder) = &mut job.decoder {
            decoder.frame(&job.request, ctx)
        } else {
            still_thumbnail(&job.request.source.uri).map(Some)
        };
        let texture = match result {
            Ok(Some(image)) => Some(ctx.load_texture(
                format!("poster-{}", job.request.id),
                image,
                egui::TextureOptions::LINEAR,
            )),
            Ok(None) if job.started.elapsed().as_secs() < 12 => {
                self.pending = Some(job);
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
                return;
            }
            _ => None,
        };
        self.store(job.request.id, texture);
    }
}

fn still_thumbnail(uri: &str) -> Result<egui::ColorImage, String> {
    let data = uri
        .strip_prefix("data:image/")
        .and_then(|s| s.split_once(','))
        .ok_or("Choose an embedded image")?;
    let image = super::decode_image(&super::raw(data.1)?)?;
    let rgba = image.thumbnail(POSTER_SIDE, POSTER_SIDE).into_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

fn collect(s: &EditorState, limit: u32) -> Result<Vec<Request>, String> {
    fn visible<'a>(layers: &'a [Layer], id: &str, at: f32) -> Option<&'a Layer> {
        layers
            .iter()
            .filter(|l| l.visible && (l.start_sec..l.end_sec).contains(&at))
            .find_map(|l| {
                if l.id == id {
                    Some(l)
                } else if l.children.is_empty() {
                    None
                } else {
                    visible(&l.children, id, at)
                }
            })
    }
    let mut requests = Vec::new();
    for t in s
        .project
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video)
    {
        let Some(clip) = t.clips.first() else {
            continue;
        };
        let Some(media) = s.project.media.iter().find(|m| {
            m.id == clip.media_id
                && (m.uri.starts_with("data:image/gif;")
                    || m.kind == MediaKind::Video && !m.uri.starts_with("data:image/"))
        }) else {
            continue;
        };
        let Some(layer) =
            visible(&s.layers, &t.id, s.playhead_sec).filter(|l| l.kind == LayerKind::Media)
        else {
            continue;
        };
        let [w, h] = [media.width.unwrap_or(0), media.height.unwrap_or(0)];
        super::validate_dimensions(w, h)?;
        let ratio = (f64::from(limit) / f64::from(w.max(h))).min(1.);
        let size = [w, h].map(|side| (f64::from(side) * ratio).round().max(1.) as u32);
        let speed = layer.speed.clamp(0.25, 4.);
        let time = crate::audio::source_elapsed(layer, s.playhead_sec);
        let start = clip.source_in_ms as f64 / 1000.;
        let end = if media.uri.starts_with("data:image/gif;") {
            start + crate::audio::source_elapsed(layer, layer.end_sec)
        } else {
            clip.source_out_ms.or(media.duration_ms).unwrap_or(0) as f64 / 1000.
        };
        if end <= start || !time.is_finite() {
            return Err("Video has an invalid source duration".into());
        }
        let position = if clip.reverse {
            end - time - 0.001
        } else {
            start + time
        };
        let seconds = position.clamp(start, (end - 0.001).max(start));
        let rate = s.project.frame_rate;
        let fps = (f64::from(rate.numerator) / f64::from(rate.denominator.max(1))).clamp(1., 240.);
        requests.push(Request {
            id: layer.id.clone(),
            source: Input {
                uri: media.uri.clone(),
                size,
                fps,
            },
            original: [w, h],
            seconds,
            speed,
            playing: s.playing && !clip.reverse && position < end,
        });
    }
    if requests.len() > 8 {
        return Err("At most eight simultaneous video streams are supported".into());
    }
    Ok(requests)
}

impl Videos {
    pub(crate) fn clear(&mut self) {
        self.active.clear()
    }

    pub(crate) fn update(&mut self, ctx: &egui::Context, s: &mut EditorState) {
        if let Err(error) = self.update_inner(ctx, s, false) {
            s.status = Some(error);
        }
    }

    pub(crate) fn render(
        &mut self,
        ctx: &egui::Context,
        s: &mut EditorState,
    ) -> Result<(), String> {
        self.update_inner(ctx, s, true)
    }

    fn update_inner(
        &mut self,
        ctx: &egui::Context,
        s: &mut EditorState,
        exact: bool,
    ) -> Result<(), String> {
        if self.active.is_empty()
            && !s
                .project
                .media
                .iter()
                .any(|m| m.kind == MediaKind::Video || m.uri.starts_with("data:image/gif;"))
        {
            return Ok(());
        }
        let limit = if exact {
            s.project.width.max(s.project.height)
        } else if self.low_quality {
            512
        } else {
            1024
        };
        let limit = limit.min(ctx.input(|i| i.max_texture_side as u32));
        let requests = collect(s, limit)?;
        self.active.retain(|id, slot| {
            let keep = requests
                .iter()
                .any(|req| req.id == *id && slot.input.same(&req.source));
            if !keep
                && s.image_previews.get(id).is_some_and(|(t, _)| {
                    slot.texture
                        .as_ref()
                        .is_some_and(|prev| prev.id() == t.id())
                })
            {
                s.image_previews.remove(id);
            }
            keep
        });
        let mut failure = None;
        for req in requests {
            let slot = self.active.entry(req.id.clone()).or_insert_with(|| Slot {
                decoder: device::Decoder::new(&req.source, ctx, exact),
                input: req.source.clone(),
                texture: None,
            });
            let result = match &mut slot.decoder {
                Ok(decoder) => decoder.frame(&req, ctx),
                Err(msg) => {
                    if exact {
                        return Err(msg.clone());
                    }
                    failure = Some(msg.clone());
                    continue;
                }
            };
            match result {
                Ok(Some(image)) => {
                    if let Some(t) = &mut slot.texture {
                        t.set(image, egui::TextureOptions::LINEAR);
                    } else {
                        slot.texture = Some(ctx.load_texture(
                            format!("frame-{}", req.id),
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    if exact {
                        return Err(e);
                    }
                    slot.decoder = Err(e.clone());
                    failure = Some(e);
                    continue;
                }
            }
            if let Some(texture) = &slot.texture {
                s.image_previews
                    .insert(req.id, (texture.clone(), req.original));
            }
        }
        failure.map_or(Ok(()), Err)
    }
}
