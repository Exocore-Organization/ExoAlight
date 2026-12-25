//! MP4 soundtrack assembly. Preserve AAC packets at unity, otherwise mix
//! clip edits in small blocks for a single platform AAC encode.
use super::{cues, Cue, EditorState, Pcm, MAX_SAMPLES};
use crate::state::{sample_pair, BorderShadowEasing, ScalarKeyframe};
use std::{
    collections::HashMap,
    io::{BufWriter, Write},
};
use tempfile::NamedTempFile;

fn value(keys: &[ScalarKeyframe], t: f32, ease: BorderShadowEasing, base: f32) -> f32 {
    sample_pair(keys, t, |k| k.time_sec, ease)
        .map_or(base, |(a, b, w)| a.value + (b.value - a.value) * w)
}

fn can_copy(cue: &Cue<'_>, pcm: &Pcm) -> bool {
    let l = cue.layer;
    pcm.aac
        && cue.start == 0.
        && l.start_sec == 0.
        && cue.clip.source_in_ms == 0
        && cue
            .clip
            .source_out_ms
            .is_none_or(|ms| ms as f64 + 1. >= pcm.seconds() * 1000.)
        && cue.end as f64 + 0.003 >= pcm.seconds()
        && l.speed == 1.
        && l.volume == 100.
        && l.volume_keyframes.is_empty()
        && l.speed_keyframes.is_empty()
}

fn mix(
    s: &EditorState,
    clips: &[Cue<'_>],
    samples: &HashMap<&str, Pcm>,
    out: &mut NamedTempFile,
    pcm16: bool,
    rate: u32,
) -> Result<(), String> {
    let mut writer = BufWriter::new(out);
    let clocks: Vec<_> = clips
        .iter()
        .map(|c| super::SourceClock::new(c.layer))
        .collect();
    let frames = (s.duration_sec as f64 * rate as f64).round() as usize;
    const BLOCK: usize = 256;
    for first in (0..frames).step_by(BLOCK) {
        let remaining = (frames - first).min(BLOCK);
        let mut buffer = [[0f32; 2]; BLOCK];
        for (c, clock) in clips.iter().zip(&clocks) {
            let Some(src) = samples.get(c.media.id.as_str()) else {
                continue;
            };
            let ch = src.channels as usize;
            let l = c.layer;
            let begin = (c.start as f64 * rate as f64).round() as usize;
            let end = (c.end as f64 * rate as f64).round() as usize;
            if first + remaining <= begin || first >= end {
                continue;
            }
            let a = begin.saturating_sub(first);
            let b = remaining.min(end - first);
            let t0 = (first + a) as f32 / rate as f32;
            let t1 = (first + b) as f32 / rate as f32;
            let gain =
                |t| (value(&l.volume_keyframes, t, l.volume_easing, l.volume) / 100.).clamp(0., 2.);
            let (g0, g1) = (gain(t0), gain(t1));
            let breakpoint = l
                .volume_keyframes
                .iter()
                .any(|k| (t0..t1).contains(&k.time_sec));
            let p0 = clock.elapsed((first + a) as f64 / rate as f64);
            let p1 = clock.elapsed((first + b) as f64 / rate as f64);
            let start = c.clip.source_in_ms as f64 * 0.001;
            let stop = c
                .clip
                .source_out_ms
                .map_or(f64::INFINITY, |v| v as f64 * 0.001);
            for (n, frame) in buffer[a..b].iter_mut().enumerate() {
                let t = n as f32 / (b - a) as f32;
                let gain_at_sample = if breakpoint {
                    gain((first + a + n) as f32 / rate as f32)
                } else {
                    g0 + (g1 - g0) * t
                };
                let pos = start + p0 + (p1 - p0) * f64::from(t);
                if pos >= stop {
                    continue;
                }
                let index = pos * src.rate as f64;
                if index >= (src.samples.len() / ch) as f64 {
                    continue;
                }
                let fraction = index.fract() as f32;
                for (side, dest) in frame.iter_mut().enumerate() {
                    let i = index as usize * ch + side.min(ch - 1);
                    let x = src.samples[i];
                    let y = src.samples.get(i + ch).copied().unwrap_or(x);
                    *dest += (x + (y - x) * fraction) * gain_at_sample;
                }
            }
        }
        for sample in buffer[..remaining].iter().flatten() {
            let value = sample.clamp(-1., 1.);
            if pcm16 {
                writer.write_all(&((value * 32767.).round() as i16).to_le_bytes())
            } else {
                writer.write_all(&value.to_le_bytes())
            }
            .map_err(|e| e.to_string())?;
        }
    }
    writer.flush().map_err(|e| e.to_string())
}

fn sources(s: &EditorState) -> Result<(Vec<Cue<'_>>, HashMap<&str, Pcm>), String> {
    let clips: Vec<_> = cues(s)
        .filter(|c| c.layer.volume > 0. || !c.layer.volume_keyframes.is_empty())
        .collect();
    let mut samples = HashMap::new();
    let mut total = 0;
    for c in &clips {
        if samples.contains_key(c.media.id.as_str()) {
            continue;
        }
        let Some(pcm) = c.pcm(MAX_SAMPLES * 2 - total)? else {
            continue;
        };
        total += pcm.samples.len();
        samples.insert(c.media.id.as_str(), pcm);
    }
    Ok((clips, samples))
}

#[cfg(not(target_os = "android"))]
pub(crate) fn input(
    cmd: &mut std::process::Command,
    s: &EditorState,
) -> Result<Option<NamedTempFile>, String> {
    let (clips, samples) = sources(s)?;
    if samples.is_empty() {
        cmd.arg("-an");
        return Ok(None);
    }
    let mut temp = NamedTempFile::new().map_err(|e| e.to_string())?;
    cmd.args(["-protocol_whitelist", "file"]);
    if let [cue] = clips.as_slice() {
        if can_copy(cue, &samples[cue.media.id.as_str()]) {
            temp.write_all(&cue.data()?).map_err(|e| e.to_string())?;
            cmd.args([
                "-f",
                "mov",
                "-enable_drefs",
                "0",
                "-use_absolute_path",
                "0",
                "-i",
            ])
            .arg(temp.path())
            .args([
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c:a",
                "copy",
                "-map_metadata",
                "-1",
            ]);
            return Ok(Some(temp));
        }
    }
    let rate = samples
        .values()
        .map(|p| p.rate)
        .max()
        .unwrap_or(48000)
        .clamp(44100, 48000);
    mix(s, &clips, &samples, &mut temp, false, rate)?;
    cmd.args(["-f", "f32le", "-ar", &rate.to_string(), "-ac", "2", "-i"])
        .arg(temp.path())
        .args([
            "-map", "0:v:0", "-map", "1:a:0", "-c:a", "aac", "-b:a", "256k",
        ]);
    Ok(Some(temp))
}

#[cfg(target_os = "android")]
pub(crate) fn android_input(s: &EditorState) -> Result<Option<(NamedTempFile, bool)>, String> {
    let (clips, samples) = sources(s)?;
    if samples.is_empty() {
        return Ok(None);
    }
    let mut file = NamedTempFile::new().map_err(|e| e.to_string())?;
    if let [cue] = clips.as_slice() {
        if can_copy(cue, &samples[cue.media.id.as_str()]) {
            file.write_all(&cue.data()?).map_err(|e| e.to_string())?;
            return Ok(Some((file, true)));
        }
    }
    mix(s, &clips, &samples, &mut file, true, 48000)?;
    Ok(Some((file, false)))
}
