//! Audio bytes live once, in the shared project media table. A timeline row
//! refers to its track by ID, just like a still image, but never paints a quad.
mod extract;
mod timing;
pub(crate) use extract::{extract, soundtrack};
pub(crate) use timing::{source_elapsed, SourceClock};
mod playback;
pub(crate) mod render;
use crate::state::{EditorState, Layer, LayerKind};
use base64::{engine::general_purpose::STANDARD, Engine};
use exoalight_shared::project::{Clip, MediaKind, MediaRef, Project, Rational, Track, TrackKind};
pub use playback::Playback;
use std::io::Cursor;
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{CODEC_TYPE_AAC, CODEC_TYPE_MP3},
    errors::Error,
    formats::FormatOptions,
    io::MediaSourceStream,
    probe::Hint,
};

pub const LIMIT: usize = 20 * 1024 * 1024;
const MAX_SAMPLES: usize = 16 * 1024 * 1024;
const AUDIO: &str = "Audio Track";
const WAVE: &str = "exoalign.audio.peaks.";
pub(crate) const AAC: &str = "data:audio/mp4;base64,";
const MP3: &str = "data:audio/mpeg;base64,";

pub fn embedded(source: &str) -> bool {
    [AAC, MP3].iter().any(|s| {
        source
            .strip_prefix(s)
            .is_some_and(|v| !v.is_empty() && v.len() <= LIMIT.div_ceil(3) * 4)
    })
}

pub fn bytes(source: &str) -> Result<Vec<u8>, String> {
    if !embedded(source) {
        return Err("Use an embedded M4A or MP3 file up to 20 MiB".into());
    }
    let bytes = STANDARD
        .decode(source.split_once(',').unwrap().1)
        .map_err(|_| "Invalid audio base64")?;
    if bytes.len() > LIMIT || bytes.is_empty() {
        return Err("Audio must contain 1 byte to 20 MiB".into());
    }
    Ok(bytes)
}

pub(crate) fn check_upload(file: std::fs::File, mime: &str) -> Result<(), String> {
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let reader = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            stream,
            &Default::default(),
            &Default::default(),
        )
        .map_err(|_| "Cannot identify audio. Use an AAC M4A or MP3 file.")?
        .format;
    let codec = if mime == "audio/mpeg" {
        CODEC_TYPE_MP3
    } else {
        CODEC_TYPE_AAC
    };
    if !reader
        .tracks()
        .iter()
        .any(|t| t.codec_params.codec == codec)
    {
        return Err("Audio codec does not match the uploaded media type".into());
    }
    Ok(())
}

struct Pcm {
    samples: Vec<f32>,
    rate: u32,
    channels: u16,
    aac: bool,
}
impl Pcm {
    fn seconds(&self) -> f64 {
        self.samples.len() as f64 / f64::from(self.rate) / f64::from(self.channels)
    }
    fn peaks(&self) -> Vec<u8> {
        let frames = self.samples.len() / self.channels as usize;
        let step = frames.div_ceil(1536).max((self.rate as usize / 100).max(1));
        self.samples
            .chunks(step * self.channels as usize)
            .map(|win| {
                let rms = (win.iter().map(|x| x * x).sum::<f32>() / win.len() as f32).sqrt();
                (rms.sqrt() * 255.).round() as u8
            })
            .collect()
    }
}
// Read packets incrementally. Never reserve using a duration from an untrusted file.
fn decode(data: Vec<u8>, budget: usize) -> Result<Pcm, String> {
    let budget = budget.min(MAX_SAMPLES);
    if data.is_empty() || data.len() > LIMIT {
        return Err("Audio must contain 1 byte to 20 MiB".into());
    }
    let presentation = extract::presentation(&data);
    let src = MediaSourceStream::new(Box::new(Cursor::new(data)), Default::default());
    let opts = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let mut reader = symphonia::default::get_probe()
        .format(&Hint::new(), src, &opts, &Default::default())
        .map_err(|_| "Cannot read audio. Choose an AAC M4A or MP3 file.")?
        .format;
    let track = reader
        .tracks()
        .iter()
        .find(|tr| matches!(tr.codec_params.codec, CODEC_TYPE_AAC | CODEC_TYPE_MP3))
        .ok_or("No AAC or MP3 audio stream")?;
    let id = track.id;
    let mut out = Pcm {
        samples: Vec::new(),
        rate: 0,
        channels: 0,
        aac: track.codec_params.codec == CODEC_TYPE_AAC,
    };
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &Default::default())
        .map_err(|e| e.to_string())?;
    let mut buf = None::<SampleBuffer<f32>>;
    loop {
        let pkt = match reader.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("Audio read error: {e}")),
        };
        if pkt.track_id() != id {
            continue;
        }
        let audio = decoder
            .decode(&pkt)
            .map_err(|e| format!("Audio decode error: {e}"))?;
        let spec = *audio.spec();
        let ch = spec.channels.count();
        if !(1..=2).contains(&ch)
            || !(8000..=96000).contains(&spec.rate)
            || out.rate != 0 && (out.rate != spec.rate || out.channels as usize != ch)
        {
            return Err("Use a mono or stereo recording at a fixed sample rate".into());
        }
        out.rate = spec.rate;
        out.channels = ch as u16;
        let need = out
            .samples
            .len()
            .saturating_add(audio.frames().saturating_mul(ch));
        if need > budget {
            return Err(
                "Audio exceeds the in-memory preview budget. Trim the recording first.".into(),
            );
        }
        // Vec's implicit doubling can exceed the remaining decoded-audio budget.
        if need > out.samples.capacity() {
            let size = need
                .max(out.samples.capacity().saturating_mul(2))
                .min(budget);
            out.samples
                .try_reserve_exact(size - out.samples.len())
                .map_err(|_| "Insufficient memory for this recording")?;
        }
        if buf
            .as_ref()
            .is_none_or(|b| b.capacity() < audio.capacity() * ch)
        {
            buf = Some(SampleBuffer::new(audio.capacity() as u64, spec));
        }
        let b = buf.as_mut().unwrap();
        b.copy_interleaved_ref(audio);
        out.samples.extend_from_slice(b.samples());
    }
    if out.samples.is_empty() {
        return Err("Empty audio stream".into());
    }
    if let (true, Some((start, span))) = (out.aac, presentation) {
        let count = out.samples.len() / out.channels as usize;
        let first = (start * f64::from(out.rate)).round() as usize;
        let len = (span * f64::from(out.rate)).round() as usize;
        let end = first.saturating_add(len).min(count);
        if first >= end {
            return Err("No audio within the clip's edit list".into());
        }
        let ch = out.channels as usize;
        out.samples.truncate(end * ch);
        if first > 0 {
            out.samples.drain(..first * ch);
        }
    }
    out.samples.shrink_to_fit();
    Ok(out)
}

pub fn insert(
    s: &mut EditorState,
    name: &str,
    data: Vec<u8>,
    frame: u64,
) -> Result<String, String> {
    let fps =
        f64::from(s.project.frame_rate.numerator) / f64::from(s.project.frame_rate.denominator);
    if frame > s.project.duration_frames {
        return Err("Place the playhead inside the project".into());
    }
    let mut url = String::new();
    if data.len() > LIMIT {
        return Err("Audio exceeds 20 MiB".into());
    }
    STANDARD.encode_string(&data, &mut url);
    let pcm = decode(data, MAX_SAMPLES)?;
    url.insert_str(0, if pcm.aac { AAC } else { MP3 });
    let seconds = pcm.seconds();
    let duration_ms = (seconds * 1000.).round().max(1.) as u64;
    let count = (seconds * fps - 1e-6).ceil().max(1.) as u64;
    let end = frame
        .checked_add(count)
        .ok_or("Clip extends beyond timeline")?;
    let title = if name.trim().is_empty() {
        "Soundtrack".to_owned()
    } else {
        name.trim().chars().take(180).collect()
    };
    let mut layer = Layer::new(
        title.clone(),
        LayerKind::Media,
        AUDIO,
        eframe::egui::Color32::from_rgb(123, 65, 195),
        (frame as f64 / fps) as f32,
        ((frame + count) as f64 / fps) as f32,
    );
    layer.start_sec = (frame as f64 / fps) as f32;
    layer.end_sec = ((frame + count) as f64 / fps) as f32;
    let id = layer.id.clone();
    s.record_history();
    s.project.duration_frames = s.project.duration_frames.max(end);
    s.duration_sec = s.duration_sec.max((end as f64 / fps) as f32);
    let media_id = if let Some(m) = s
        .project
        .media
        .iter()
        .find(|m| m.kind == MediaKind::Audio && &*m.uri == url)
    {
        m.id.clone()
    } else {
        let key = crate::state::unique_id("audio");
        s.project.media.push(MediaRef {
            id: key.clone(),
            kind: MediaKind::Audio,
            uri: url.into(),
            duration_ms: Some(duration_ms),
            width: None,
            height: None,
            checksum_sha256: None,
        });
        key
    };
    s.project
        .metadata
        .insert(format!("{WAVE}{media_id}"), serde_json::json!(pcm.peaks()));
    s.project.tracks.push(Track {
        id: id.clone(),
        kind: TrackKind::Audio,
        name: title,
        hidden: false,
        muted: false,
        clips: vec![Clip {
            id: crate::state::unique_id("clip"),
            media_id,
            start_frame: frame,
            duration_frames: count,
            source_in_ms: 0,
            source_out_ms: Some(duration_ms),
            playback_speed: Rational::ONE,
            reverse: false,
            effects: Vec::new(),
            keyframes: Default::default(),
        }],
    });
    s.set_group_path(Vec::new());
    s.layers.insert(0, layer);
    s.select_layer(Some(id.clone()));
    s.dirty = true;
    s.status = Some(format!("Added audio · {seconds:.2} s"));
    Ok(id)
}

pub fn is_audio(layer: &Layer) -> bool {
    layer.kind == LayerKind::Media && layer.shape == AUDIO
}
pub fn waveform<'a>(p: &'a Project, l: &Layer) -> Option<(&'a [serde_json::Value], f32, f32)> {
    if !is_audio(l) {
        return None;
    }
    let clip = p
        .tracks
        .iter()
        .find(|t| t.id == l.id && t.kind == TrackKind::Audio)?
        .clips
        .first()?;
    let ms = p
        .media
        .iter()
        .find(|m| m.id == clip.media_id)?
        .duration_ms?
        .max(1) as f32;
    let peaks = p
        .metadata
        .get(&format!("{WAVE}{}", clip.media_id))?
        .as_array()?;
    Some((peaks, clip.source_in_ms as f32 / ms, 1000. / ms))
}

pub fn advance_in(p: &mut Project, id: &str, sec: f32) {
    if let Some(c) = p
        .tracks
        .iter_mut()
        .find(|t| t.id == id && matches!(t.kind, TrackKind::Audio | TrackKind::Video))
        .and_then(|t| t.clips.first_mut())
    {
        if !p.media.iter().any(|m| {
            m.id == c.media_id
                && (m.kind == MediaKind::Audio
                    || m.uri.starts_with("data:image/gif;")
                    || m.kind == MediaKind::Video && !m.uri.starts_with("data:image/"))
        }) {
            return;
        }
        c.source_in_ms = c
            .source_in_ms
            .saturating_add((sec * 1000.).round() as u64)
            .min(c.source_out_ms.unwrap_or(u64::MAX).saturating_sub(1));
    }
}

pub struct Cue<'a> {
    pub layer: &'a Layer,
    pub media: &'a MediaRef,
    pub clip: &'a Clip,
    pub start: f32,
    pub end: f32,
}
impl Cue<'_> {
    fn offset(&self, t: f32) -> Option<f32> {
        if !(self.start..self.end).contains(&t) {
            return None;
        }
        let pos = self.clip.source_in_ms as f32 * 0.001 + source_elapsed(self.layer, t) as f32;
        if self
            .clip
            .source_out_ms
            .is_some_and(|end| pos >= end as f32 * 0.001)
        {
            return None;
        }
        Some(pos)
    }
    fn data(&self) -> Result<Vec<u8>, String> {
        if self.media.kind == MediaKind::Audio {
            return bytes(&self.media.uri);
        }
        crate::media::bytes(&self.media.uri)
    }
    fn pcm(&self, budget: usize) -> Result<Option<Pcm>, String> {
        match decode(self.data()?, budget) {
            Err(msg)
                if self.media.kind == MediaKind::Video && msg == "No AAC or MP3 audio stream" =>
            {
                Ok(None)
            }
            other => other.map(Some),
        }
    }
}

pub fn cues(s: &EditorState) -> impl Iterator<Item = Cue<'_>> {
    fn find<'a>(
        items: &'a [Layer],
        id: &str,
        start: f32,
        end: f32,
    ) -> Option<(&'a Layer, f32, f32)> {
        items.iter().filter(|l| l.visible).find_map(|l| {
            let left = start.max(l.start_sec);
            let right = end.min(l.end_sec);
            if l.id == id {
                Some((l, left, right))
            } else if l.children.is_empty() || l.muted_audio {
                None
            } else {
                find(&l.children, id, left, right)
            }
        })
    }
    s.project
        .tracks
        .iter()
        .filter(|t| matches!(t.kind, TrackKind::Audio | TrackKind::Video))
        .filter_map(|t| {
            let clip = t.clips.first()?;
            let media = s.project.media.iter().find(|m| {
                m.id == clip.media_id
                    && (m.kind == MediaKind::Audio
                        || m.kind == MediaKind::Video && !m.uri.starts_with("data:image/"))
            })?;
            if media.kind == MediaKind::Video
                && s.project
                    .metadata
                    .get(&format!("exoalign.video.audio.{}", media.id))
                    .and_then(|x| x.as_bool())
                    == Some(false)
            {
                return None;
            }
            let (l, start, end) = find(&s.layers, &t.id, 0., s.duration_sec)?;
            if l.muted_audio || l.kind != LayerKind::Media || end <= start {
                return None;
            }
            Some(Cue {
                layer: l,
                media,
                clip,
                start,
                end,
            })
        })
}
