//! One output per editor and one decoded buffer per media item, shared across edits and splits.
use super::{cues, Cue, EditorState, Pcm, MAX_SAMPLES};
use std::{collections::HashMap, sync::Arc};
#[path = "native.rs"]
mod device;

struct Buffer {
    uri: Arc<str>,
    audio: device::Buffer,
    duration: f32,
    size: usize,
}
struct Playing {
    source: device::Voice,
    key: String,
    speed: f32,
}
#[derive(Default)]
pub struct Playback {
    project: String,
    voices: HashMap<String, Playing>,
    clips: HashMap<String, Buffer>,
    output: Option<device::Output>,
    unavailable: HashMap<String, Arc<str>>,
    last: Option<f32>,
    remainder: f64,
}
impl Playback {
    pub(crate) fn subframe(&self) -> f32 {
        self.remainder as f32
    }
    // Prefer the device clock while a continuous clip is running. A seek always wins.
    pub fn advance(&mut self, s: &EditorState, dt: f32) -> f32 {
        if self.last == Some(s.playhead_sec) && s.project.id == self.project {
            for cue in cues(s) {
                if !cue.layer.speed_keyframes.is_empty() {
                    continue;
                }
                if let Some(v) = self.voices.get(&cue.layer.id) {
                    if let Some(pos) = v.source.position() {
                        let time = cue.layer.start_sec
                            + (pos - cue.clip.source_in_ms as f32 * 0.001) / v.speed;
                        if time > s.playhead_sec && (time - s.playhead_sec - dt).abs() < 1.0 {
                            let frame = (time as f64 * s.fps() as f64 + 1e-5).floor();
                            self.remainder = (time as f64 - frame / s.fps() as f64).max(0.);
                            return frame as f32 / s.fps();
                        }
                    }
                }
            }
        }
        // Preserve subframe time on displays faster than the composition.
        if self.last.is_some_and(|last| last != s.playhead_sec) {
            self.remainder = 0.;
        }
        let elapsed = self.remainder + dt as f64;
        let fps = s.fps() as f64;
        let frames = (elapsed * fps + 1e-7).floor();
        self.remainder = elapsed - frames / fps;
        (s.frame(s.playhead_sec) as f64 + frames) as f32 / s.fps()
    }
    pub fn update(&mut self, s: Option<&mut EditorState>) {
        let Some(s) = s else {
            if !self.project.is_empty() {
                *self = Self::default()
            }
            return;
        };
        if self.project != s.project.id {
            *self = Self {
                project: s.project.id.clone(),
                ..Self::default()
            };
        }
        // A structural MCP edit reparses all data URLs. Compare a replaced
        // Arc only once so unchanged media keep their original decoded buffer.
        let current = |id: &String, uri: &mut Arc<str>| {
            let Some(m) = s.project.media.iter().find(|m| m.id == *id) else {
                return false;
            };
            if !Arc::ptr_eq(&m.uri, uri) {
                if m.uri != *uri {
                    return false;
                }
                *uri = m.uri.clone();
            }
            true
        };
        self.clips.retain(|id, buf| current(id, &mut buf.uri));
        self.unavailable.retain(current);
        if !s.playing {
            self.voices.clear();
            self.last = None;
            self.remainder = 0.;
            self.unavailable.clear();
            return;
        }
        let playhead = s.playhead_sec;
        // Do not leave stale voices sounding when a clip is hidden, muted, removed or trimmed.
        let active: Vec<_> = cues(s)
            .filter_map(|cue| {
                if self.unavailable.contains_key(&cue.media.id) {
                    return None;
                }
                let offset = cue.offset(playhead)?;
                Some((cue, offset))
            })
            .collect();
        self.voices.retain(|id, v| {
            self.clips.contains_key(&v.key)
                && active
                    .iter()
                    .any(|(cue, _)| cue.layer.id == *id && v.key == cue.media.id)
        });
        let mut error = None;
        for (cue, offset) in active {
            if let Err(msg) = self.update_voice(&cue, offset) {
                // An unsupported video soundtrack must not silence other clips
                // or force the decoder to retry on every preview frame.
                self.unavailable
                    .insert(cue.media.id.clone(), cue.media.uri.clone());
                error = Some(format!("Cannot play {}. {msg}", cue.layer.name));
            }
        }
        if error.is_some() {
            s.status = error;
        }
        self.last = Some(playhead);
    }
    fn update_voice(&mut self, c: &Cue<'_>, offset: f32) -> Result<(), String> {
        let id = &c.layer.id;
        let speed = c.layer.speed.clamp(0.25, 4.);
        let gain = (c.layer.volume / 100.).clamp(0., 2.);
        if let Some(v) = self.voices.get_mut(id) {
            let drift = v
                .source
                .position()
                .is_some_and(|p| (p - offset).abs() > 0.12 * speed.max(1.));
            if !drift {
                if speed != v.speed {
                    v.source.speed(speed);
                    v.speed = speed;
                }
                v.source.volume(gain);
                return Ok(());
            }
        }
        self.voices.remove(id);
        let key = &c.media.id;
        if !self.clips.contains_key(key) {
            // Release inactive buffers before starting another full decode.
            self.clips
                .retain(|k, _| self.voices.values().any(|v| v.key == *k));
            let room = MAX_SAMPLES - self.clips.values().map(|b| b.size).sum::<usize>();
            let Some(pcm) = c.pcm(room)? else {
                self.unavailable.insert(key.clone(), c.media.uri.clone());
                return Ok(());
            };
            let size = pcm.samples.len();
            if self.output.is_none() {
                self.output = Some(device::Output::new()?)
            }
            let duration = pcm.seconds() as f32;
            let audio = self.output.as_ref().unwrap().buffer(pcm)?;
            self.clips.insert(
                key.clone(),
                Buffer {
                    uri: c.media.uri.clone(),
                    audio,
                    size,
                    duration,
                },
            );
        }
        let clip = &self.clips[key];
        if offset >= clip.duration {
            return Ok(());
        }
        let source = self
            .output
            .as_ref()
            .unwrap()
            .play(&clip.audio, offset, speed, gain)?;
        self.voices.insert(
            id.clone(),
            Playing {
                source,
                key: key.clone(),
                speed,
            },
        );
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
