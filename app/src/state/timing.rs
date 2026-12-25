//! Project files store seconds and media offsets in ms. Keep editing decisions
//! in composition frames, converting only at the layer and decoder boundaries.
use super::{find_layer_mut, EditorSnapshot, EditorState, Layer, LayerKind};
use crate::audio::SourceClock;
use exoalight_shared::project::{MediaKind, Project};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    Start,
    End,
    Move,
}

struct Source {
    clock: SourceClock,
    origin_ms: f64,
    limit_ms: f64,
    lower_ms: f64,
    reverse: bool,
}

impl Source {
    fn for_layer(project: &Project, layer: &Layer) -> Option<Self> {
        if layer.kind != LayerKind::Media {
            return None;
        }
        let clip = project
            .tracks
            .iter()
            .find(|t| t.id == layer.id)?
            .clips
            .first()?;
        let media = project.media.iter().find(|m| m.id == clip.media_id)?;
        if media.kind == MediaKind::Image || media.uri.starts_with("data:image/") {
            return None;
        }
        // Older projects may lack a probe duration. In that case allow
        // recovery of the known interval, never guess extra footage.
        let clock = SourceClock::new(layer);
        let limit = media.duration_ms.or(clip.source_out_ms).unwrap_or_else(|| {
            clip.source_in_ms
                .saturating_add((clock.elapsed(layer.end_sec as f64) * 1000.).round() as u64)
        });
        let end = clip.source_out_ms.unwrap_or(limit).min(limit);
        Some(Self {
            clock,
            lower_ms: if clip.reverse {
                clip.source_in_ms as f64
            } else {
                0.
            },
            origin_ms: if clip.reverse { end } else { clip.source_in_ms } as f64,
            limit_ms: if clip.reverse { limit } else { end } as f64,
            reverse: clip.reverse,
        })
    }

    fn offset(&self, frame: i64, fps: f32) -> f64 {
        let elapsed = self.clock.signed_elapsed_ms((frame as f32 / fps).into());
        self.origin_ms + if self.reverse { -elapsed } else { elapsed }
    }
}

pub(crate) struct ClipDrag {
    id: String,
    pub edge: Edge,
    pub anchor: f32,
    pub rate: f32,
    original: [i64; 2],
    current: [i64; 2],
    source: Option<Source>,
    key_times: Vec<f32>,
    before: Box<EditorSnapshot>,
}

impl ClipDrag {
    fn constrain(&self, mut delta: i64, fps: f32) -> [i64; 2] {
        let [start, end] = self.original;
        match self.edge {
            Edge::Move => {
                delta = delta.max(-start);
                [start + delta, end + delta]
            }
            Edge::Start => {
                let mut lo = (start + delta).clamp(0, end - 1);
                if let Some(src) = &self.source {
                    let mut hi = start;
                    while lo < hi {
                        let mid = (lo + hi) / 2;
                        let offset = src.offset(mid, fps);
                        if offset >= src.lower_ms && offset <= src.limit_ms {
                            hi = mid
                        } else {
                            lo = mid + 1
                        }
                    }
                }
                [lo, end]
            }
            Edge::End => {
                let mut hi = (end + delta).max(start + 1);
                if let Some(src) = &self.source {
                    // Include a partial final frame, matching the media importer.
                    // Speed ramps are monotone in source time, so no per-frame scan.
                    let mut lo = start + 1;
                    while lo < hi {
                        let mid = (lo + hi + 1) / 2;
                        let offset = src.offset(mid - 1, fps);
                        if offset > src.lower_ms && offset < src.limit_ms {
                            lo = mid
                        } else {
                            hi = mid - 1
                        }
                    }
                }
                [start, hi]
            }
        }
    }

    pub fn readout(&self, s: &EditorState) -> [String; 6] {
        let [a, b] = self.current;
        let duration = b - a;
        let change = if self.edge == Edge::End {
            b - self.original[1]
        } else {
            a - self.original[0]
        };
        let (input, output) = self.source.as_ref().map_or((0, duration), |src| {
            let start = if self.edge == Edge::Move {
                self.original[0]
            } else {
                a
            };
            let at = |frame| {
                s.frame(
                    (src.offset(frame, s.fps())
                        .clamp(src.lower_ms.min(src.limit_ms), src.limit_ms)
                        / 1000.) as f32,
                )
            };
            (at(start), at(start + duration))
        });
        [
            s.frame_code(a),
            s.frame_code(b),
            s.frame_code(duration),
            s.frame_code(input),
            s.frame_code(output),
            format!(
                "{}{}",
                if change < 0 { "−" } else { "+" },
                s.frame_code(change.abs())
            ),
        ]
    }
}

impl EditorState {
    pub(crate) fn frame(&self, seconds: f32) -> i64 {
        (seconds.max(0.) as f64 * self.fps() as f64).round() as i64
    }
    pub(crate) fn frame_code(&self, frame: i64) -> String {
        let fps = self.fps().round().max(1.) as i64;
        format!(
            "{:02}:{:02}:{:02}",
            frame / fps / 60,
            frame / fps % 60,
            frame % fps
        )
    }
    pub(crate) fn seek_frame(&mut self, frame: i64) {
        self.playing = false;
        let time = (frame.max(0) as f32 / self.fps()).min(self.duration_sec);
        if time != self.playhead_sec {
            self.seek(time);
        }
    }
    pub(crate) fn begin_clip_drag(&mut self, id: String, edge: Edge, anchor: f32, rate: f32) {
        if self.timeline_drag_start.is_some()
            || self.holding_track()
            || self.viewport_drag.is_some()
        {
            return;
        }
        let Some(l) = self.active_layers().iter().find(|l| l.id == id) else {
            return;
        };
        let start = self.frame(l.start_sec);
        let original = [start, self.frame(l.end_sec).max(start + 1)];
        self.timeline_drag_start = Some(ClipDrag {
            source: Source::for_layer(&self.project, l),
            before: Box::new(self.snapshot()),
            key_times: Vec::new(),
            id: id.clone(),
            edge,
            anchor,
            rate,
            original,
            current: original,
        });
        self.playing = false;
        if self.selected_layer.as_ref() != Some(&id) && !self.is_multi() {
            self.select_layer(Some(id));
        }
    }

    fn snap_delta(&self, drag: &ClipDrag, delta: i64) -> i64 {
        let mut best = self.snap_pixels * self.fps() / drag.rate;
        let mut result = delta;
        let mut consider = |seconds| {
            let target = self.frame(seconds);
            for (i, &edge) in drag.original.iter().enumerate() {
                if (drag.edge == Edge::Start && i == 1) || (drag.edge == Edge::End && i == 0) {
                    continue;
                }
                let distance = (target - edge - delta).abs() as f32;
                if distance <= best {
                    best = distance;
                    result = target - edge;
                }
            }
        };
        consider(self.playhead_sec);
        for &m in &self.markers {
            consider(m);
        }
        for l in self.active_layers().iter().filter(|l| l.id != drag.id) {
            consider(l.start_sec);
            consider(l.end_sec);
        }
        result
    }

    pub(crate) fn adjust_clip(&mut self, delta: i64, snap: bool) {
        let Some(mut drag) = self.timeline_drag_start.take() else {
            return;
        };
        let fps = self.fps();
        let delta = if snap && self.snapping && delta != 0 {
            self.snap_delta(&drag, delta)
        } else {
            delta
        };
        let range = drag.constrain(delta, fps);
        if drag.current != range {
            let [start, end] = range.map(|f| f as f32 / fps);
            let aspect = self.project.width.max(1) as f32 / self.project.height.max(1) as f32;
            let time = self.playhead_sec;
            if let Some(layer) = find_layer_mut(&mut self.layers, &drag.id) {
                if drag.edge == Edge::Move {
                    // Reapply from a fixed origin, including all child and key
                    // times. Incremental shifts would drift over long drags.
                    if drag.key_times.is_empty() {
                        layer.visit_times(&mut |t| drag.key_times.push(*t));
                    }
                    let mut times = drag.key_times.iter();
                    let seconds = (range[0] - drag.original[0]) as f64 / fps as f64;
                    layer.visit_times(&mut |t| {
                        if let Some(original) = times.next() {
                            *t = (*original as f64 + seconds) as f32;
                        }
                    });
                }
                layer.start_sec = start;
                layer.end_sec = end;
                layer.sample(time, aspect);
            }
            if let Some(clip) = self
                .project
                .tracks
                .iter_mut()
                .find(|t| t.id == drag.id)
                .and_then(|t| t.clips.first_mut())
            {
                clip.start_frame = range[0] as u64;
                clip.duration_frames = (range[1] - range[0]) as u64;
                // Keep the decoder's far limit so a right trim can be
                // extended again. The visible out point follows duration.
                if let Some(source) = drag.source.as_ref().filter(|_| drag.edge == Edge::Start) {
                    let offset = source
                        .offset(range[0], fps)
                        .round()
                        .clamp(0., source.limit_ms) as u64;
                    if source.reverse {
                        clip.source_out_ms = Some(offset.max(clip.source_in_ms.saturating_add(1)));
                    } else {
                        clip.source_in_ms = offset.min((source.limit_ms as u64).saturating_sub(1));
                    }
                }
            }
            drag.current = range;
        }
        self.timeline_drag_start = Some(drag);
    }

    pub(crate) fn finish_clip_drag(&mut self, cancel: bool) {
        let Some(drag) = self.timeline_drag_start.take() else {
            return;
        };
        if cancel || drag.current == drag.original {
            self.layers = drag.before.layers;
            self.project.tracks = drag.before.tracks;
            if cancel {
                self.selected_layer = drag.before.selected_layer;
                self.selected_ids = drag.before.selected_ids;
                self.tab = drag.before.tab;
                self.inspector_open = drag.before.inspector_open;
            }
            return;
        }
        let [start, end] = drag.current.map(|f| f as f32 / self.fps());
        self.record_snapshot(*drag.before);
        self.duration_sec = self.duration_sec.max(end);
        self.project.duration_frames = self.frame(self.duration_sec).max(1) as u64;
        for id in &self.group_path {
            if let Some(parent) = find_layer_mut(&mut self.layers, id) {
                parent.start_sec = parent.start_sec.min(start);
                parent.end_sec = parent.end_sec.max(end);
            }
        }
        self.dirty = true;
        self.seek(self.playhead_sec);
    }

    pub(crate) fn trim_selected_to_playhead(&mut self, start: bool) {
        self.align_to_playhead(start, false);
    }
    pub(crate) fn align_to_playhead(&mut self, start: bool, moving: bool) {
        self.align_to_frame(start, moving, self.frame(self.playhead_sec));
    }

    pub(crate) fn align_to_frame(&mut self, start: bool, moving: bool, at: i64) {
        if self.timeline_drag_start.is_some() {
            return;
        }
        let Some(l) = self.selected() else { return };
        let a = self.frame(l.start_sec);
        let b = self.frame(l.end_sec);
        if moving && !start && at < b - a {
            self.status = Some("Not enough time before the playhead for this layer".into());
            return;
        }
        if !moving && ((start && at >= b) || (!start && at <= a)) {
            self.status = Some("Keep at least one frame in the layer".into());
            return;
        }
        let edge = if moving {
            Edge::Move
        } else if start {
            Edge::Start
        } else {
            Edge::End
        };
        self.begin_clip_drag(l.id.clone(), edge, 0., 1.);
        self.adjust_clip(at - if start { a } else { b }, false);
        if self
            .timeline_drag_start
            .as_ref()
            .is_some_and(|d| d.current[usize::from(!start)] != at)
        {
            self.status = Some("Reached the source media boundary".into());
        }
        self.finish_clip_drag(false);
    }
}
