//! Lossless stream separation for the editor and MCP. Rebuild an audio-only
//! movie with its own chunk offsets. Keep edit lists, timing and AAC packets.
use super::*;
use crate::media::mp4::{boxes, child, wide, word};

fn atom(dest: &mut Vec<u8>, kind: &[u8], body: &[u8]) {
    dest.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
    dest.extend_from_slice(kind);
    dest.extend_from_slice(body);
}

fn rewrite(parent: &[u8], which: &[u8], body: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    for (kind, original) in boxes(parent) {
        atom(&mut data, kind, if kind == which { body } else { original });
    }
    data
}

fn audio_track(movie: &[u8]) -> Option<&[u8]> {
    boxes(movie)
        .find(|(kind, item)| {
            *kind == b"trak"
                && child(item, b"mdia")
                    .and_then(|v| child(v, b"hdlr"))
                    .and_then(|v| v.get(8..12))
                    == Some(b"soun")
        })
        .map(|(_, v)| v)
}

// FFmpeg and many cameras use a single edit to skip encoder priming and
// discard padding. Symphonia decodes the complete AAC packets. Trim only
// that decoded preview, leaving the original M4A for lossless passthrough.
pub(super) fn presentation(data: &[u8]) -> Option<(f64, f64)> {
    fn scale(header: &[u8]) -> Option<f64> {
        let ticks = word(
            header,
            match header.first()? {
                0 => 12,
                1 => 20,
                _ => return None,
            },
        )?;
        (ticks > 0).then_some(ticks as f64)
    }
    let movie = child(data, b"moov")?;
    let track = audio_track(movie)?;
    let edits = child(child(track, b"edts")?, b"elst")?;
    if word(edits, 4)? != 1 {
        return None;
    }
    let (duration, start, rate) = match edits.first()? {
        0 => (
            u64::from(word(edits, 8)?),
            i64::from(word(edits, 12)? as i32),
            word(edits, 16)?,
        ),
        1 => (wide(edits, 8)?, wide(edits, 16)? as i64, word(edits, 24)?),
        _ => return None,
    };
    if rate != 0x00010000 || start < 0 || duration == 0 {
        return None;
    }
    let media = scale(child(child(track, b"mdia")?, b"mdhd")?)?;
    let wall = scale(child(movie, b"mvhd")?)?;
    Some((start as f64 / media, duration as f64 / wall))
}

/// Copy only the samples in the audio table. A malformed offset may never
/// grow the result beyond the input length or refer outside an mdat box.
fn demux(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() > LIMIT {
        return None;
    }
    let movie = child(data, b"moov")?;
    let track = audio_track(movie)?;
    let mdia = child(track, b"mdia")?;
    let minf = child(mdia, b"minf")?;
    let table = child(minf, b"stbl")?;
    let desc = child(table, b"stsd")?;
    if word(desc, 4)? != 1 || desc.get(12..16)? != b"mp4a" {
        return None;
    }
    let stsc = child(table, b"stsc")?;
    let sizes = child(table, b"stsz")?;
    let fixed = word(sizes, 4)? as usize;
    let count = word(sizes, 8)? as usize;
    let runs = word(stsc, 4)? as usize;
    let (field, positions, step) = if let Some(words) = child(table, b"stco") {
        (b"stco", words, 4)
    } else {
        (b"co64", child(table, b"co64")?, 8)
    };
    let chunks = word(positions, 4)? as usize;
    if count == 0
        || count > MAX_SAMPLES
        || chunks == 0
        || chunks > count
        || runs == 0
        || runs > chunks
        || word(stsc, 8)? != 1
        || positions.len() != 8 + step * chunks
    {
        return None;
    }
    let mut out = Vec::new();
    atom(&mut out, b"ftyp", b"M4A \0\0\x02\0M4A isommp42");
    let header = out.len();
    atom(&mut out, b"mdat", &[]);
    let mut offsets = positions.to_vec();
    let mut run = 0;
    let mut sample = 0;
    let regions: Vec<_> = boxes(data)
        .filter(|(kind, _)| *kind == b"mdat")
        .take(1024)
        .map(|(_, body)| {
            let base = body.as_ptr() as usize - data.as_ptr() as usize;
            base..base + body.len()
        })
        .collect();
    for n in 0..chunks {
        if run + 1 < runs && word(stsc, 8 + (run + 1) * 12)? as usize == n + 1 {
            run += 1
        }
        let number = word(stsc, 12 + 12 * run)? as usize;
        if number == 0 || number > count - sample || word(stsc, 16 + 12 * run)? != 1 {
            return None;
        }
        let length = if fixed != 0 {
            fixed.checked_mul(number)?
        } else {
            (sample..sample + number).try_fold(0usize, |sum, i| {
                sum.checked_add(word(sizes, 12 + 4 * i)? as usize)
            })?
        };
        sample += number;
        if length == 0 || out.len().checked_add(length)? > data.len() {
            return None;
        }
        let i = 8 + n * step;
        let from = if step == 4 {
            offsets[i..i + 4].copy_from_slice(&(out.len() as u32).to_be_bytes());
            word(positions, i)? as usize
        } else {
            offsets[i..i + 8].copy_from_slice(&(out.len() as u64).to_be_bytes());
            usize::try_from(wide(positions, i)?).ok()?
        };
        let to = from.checked_add(length)?;
        if !regions.iter().any(|r| from >= r.start && to <= r.end) {
            return None;
        }
        out.extend_from_slice(data.get(from..to)?);
    }
    if sample != count || run + 1 != runs {
        return None;
    }
    let len = (out.len() - header) as u32;
    out[header..header + 4].copy_from_slice(&len.to_be_bytes());
    let stbl = rewrite(table, field, &offsets);
    let minf = rewrite(minf, b"stbl", &stbl);
    let mdia = rewrite(mdia, b"minf", &minf);
    let track = rewrite(track, b"mdia", &mdia);
    let mut moov = Vec::new();
    atom(&mut moov, b"mvhd", child(movie, b"mvhd")?);
    atom(&mut moov, b"trak", &track);
    atom(&mut out, b"moov", &moov);
    Some(out)
}

pub(crate) fn soundtrack(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let moov = child(bytes, b"moov").ok_or("Cannot inspect this MP4. Check the original file.")?;
    if audio_track(moov).is_none() {
        return Err("No audio stream in this MP4 copy. Check media_list for an original with sound or a separate track.".into());
    }
    demux(bytes).ok_or_else(|| "Audio stream present but extraction failed. Use a self-contained MP4 with supported AAC or upload the original audio separately.".into())
}

pub(crate) fn extract(s: &mut EditorState) -> Result<String, String> {
    let layer = s.selected().ok_or("Select a video layer")?;
    let (index, video) = s
        .active_layers()
        .iter()
        .enumerate()
        .find(|(_, l)| l.id == layer.id)
        .ok_or("Open the group containing the video")?;
    let clip = s
        .project
        .tracks
        .iter()
        .find(|t| t.id == video.id)
        .and_then(|t| t.clips.first())
        .ok_or("Missing video clip")?
        .clone();
    let media = s
        .project
        .media
        .iter()
        .find(|m| m.id == clip.media_id && m.kind == MediaKind::Video)
        .ok_or("Select an MP4 video")?;
    let audio = soundtrack(&crate::media::bytes(&media.uri)?)?;
    let path = s.group_path.clone();
    let v = video.clone();
    let frame = (video.start_sec * s.fps()).round() as u64;
    // insert records the only undo snapshot, after the input is fully validated.
    let duration = (s.duration_sec, s.project.duration_frames);
    let id = insert(s, &format!("{} · Audio", v.name), audio, frame)?;
    // An extracted clip inherits the edited video span. In particular, do
    // not extend a trimmed project to the length of the original recording.
    (s.duration_sec, s.project.duration_frames) = duration;
    let mut row = s.layers.remove(0);
    row.start_sec = v.start_sec;
    row.end_sec = v.end_sec;
    row.volume = v.volume;
    row.volume_keyframes = v.volume_keyframes;
    row.volume_easing = v.volume_easing;
    row.speed = v.speed;
    row.speed_keyframes = v.speed_keyframes;
    row.speed_easing = v.speed_easing;
    if let Some(c) = s
        .project
        .tracks
        .iter_mut()
        .find(|t| t.id == id)
        .and_then(|t| t.clips.first_mut())
    {
        c.source_in_ms = clip.source_in_ms;
        c.source_out_ms = clip.source_out_ms.or(c.source_out_ms);
        c.duration_frames = clip.duration_frames;
        c.playback_speed = clip.playback_speed;
        c.start_frame = clip.start_frame;
    }
    s.set_group_path(path);
    s.active_layers_mut()[index].muted_audio = true;
    s.active_layers_mut().insert(index, row);
    s.select_layer(Some(id.clone()));
    s.status = Some("Extracted audio · video sound muted".into());
    Ok(id)
}
