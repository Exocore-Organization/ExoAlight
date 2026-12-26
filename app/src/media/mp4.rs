//! Read only the ISO-BMFF headers needed for a picker's composition settings.
//! Pixel data is decoded by FFmpeg, never loaded as a sequence.
#[derive(Debug)]
pub(crate) struct Info {
    pub size: [u32; 2],
    pub duration_ms: u64,
    pub picture_ms: u64,
    #[cfg(target_os = "android")]
    pub constant_fps: f64,
    pub fps: Option<f32>,
    pub has_audio: bool,
}

pub(crate) fn word(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

pub(crate) fn wide(data: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_be_bytes(
        data.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

pub(crate) fn boxes(mut data: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let kind = data.get(4..8)?;
        let (size, header) = match word(data, 0)? {
            0 => (data.len(), 8),
            1 => (usize::try_from(wide(data, 8)?).ok()?, 16),
            n => (n as usize, 8),
        };
        let inner = data.get(header..size)?;
        data = &data[size..];
        Some((kind, inner))
    })
}

pub(crate) fn child<'a>(parent: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(parent)
        .find(|(kind, _)| *kind == name)
        .map(|(_, data)| data)
}

fn timing(header: &[u8]) -> Option<(u32, u64)> {
    match header.first()? {
        0 => Some((word(header, 12)?, u64::from(word(header, 16)?))),
        1 => Some((word(header, 20)?, wide(header, 24)?)),
        _ => None,
    }
}

fn milliseconds(scale: u32, duration: u64) -> Option<u64> {
    if scale == 0 || duration == 0 || duration == u64::MAX {
        return None;
    }
    let millis = (u128::from(duration) * 1000 + u128::from(scale) / 2) / u128::from(scale);
    u64::try_from(millis.max(1)).ok()
}

pub(crate) fn probe(data: &[u8]) -> Result<Info, String> {
    const INVALID: &str = "Invalid MP4 headers. Choose a complete, local video.";
    let moov = child(data, b"moov").ok_or(INVALID)?;
    if child(data, b"ftyp").is_none() || child(data, b"mdat").is_none_or(|m| m.is_empty()) {
        return Err(INVALID.into());
    }
    let (movie_scale, movie_duration) =
        timing(child(moov, b"mvhd").ok_or(INVALID)?).ok_or(INVALID)?;
    let mut has_audio = false;
    let mut video = None;
    for (_, track) in boxes(moov).filter(|(kind, _)| *kind == b"trak") {
        let Some(mdia) = child(track, b"mdia") else {
            continue;
        };
        let Some(handler) = child(mdia, b"hdlr").and_then(|h| h.get(8..12)) else {
            continue;
        };
        let Some(minf) = child(mdia, b"minf") else {
            continue;
        };
        if let Some(refs) = child(minf, b"dinf")
            .and_then(|v| child(v, b"dref"))
            .and_then(|v| v.get(8..))
        {
            if boxes(refs)
                .any(|(kind, item)| kind != b"url " || word(item, 0).is_none_or(|f| f & 1 == 0))
            {
                return Err("Choose a self-contained MP4 without external media references".into());
            }
        }
        if handler == b"soun" {
            has_audio = true;
        }
        if handler != b"vide" || video.is_some() {
            continue;
        }
        let tkhd = child(track, b"tkhd").ok_or(INVALID)?;
        let (matrix, ticks) = match tkhd.first() {
            Some(0) => (40, u64::from(word(tkhd, 20).ok_or(INVALID)?)),
            Some(1) => (52, wide(tkhd, 28).ok_or(INVALID)?),
            _ => return Err(INVALID.into()),
        };
        let mut size = [
            word(tkhd, matrix + 36).ok_or(INVALID)? >> 16,
            word(tkhd, matrix + 40).ok_or(INVALID)? >> 16,
        ];
        // 90- and 270-degree rotations are common on recordings made on a phone.
        if word(tkhd, matrix) == Some(0)
            && word(tkhd, matrix + 16) == Some(0)
            && word(tkhd, matrix + 4).is_some_and(|b| b != 0)
        {
            size.swap(0, 1);
        }
        let (scale, duration) = timing(child(mdia, b"mdhd").ok_or(INVALID)?).ok_or(INVALID)?;
        let duration_ms = milliseconds(movie_scale, ticks)
            .or_else(|| milliseconds(scale, duration))
            .or_else(|| milliseconds(movie_scale, movie_duration))
            .filter(|n| *n <= 24 * 60 * 60 * 1000)
            .ok_or("Cannot determine a valid MP4 duration")?;
        let stbl = child(minf, b"stbl").ok_or(INVALID)?;
        let samples = child(stbl, b"stsz").and_then(|table| word(table, 8));
        let fps = samples
            .map(|count| (f64::from(count) * f64::from(scale) / duration as f64) as f32)
            .filter(|v| v.is_finite() && (0.1..=240.).contains(v));
        if let Some(desc) = child(stbl, b"stsd").and_then(|v| v.get(8..)) {
            if let Some((kind, item)) = boxes(desc).next() {
                if kind == b"encv" {
                    return Err("Encrypted video is not supported".into());
                }
                if let Some(dims) = word(item, 24) {
                    super::validate_dimensions(dims >> 16, dims & 0xffff)?;
                }
            }
        }
        super::validate_dimensions(size[0], size[1])?;
        // Android can batch indexed reads only when the timestamps are uniform.
        // Keep timestamp lookup for variable-rate recordings and edited starts.
        let uniform = child(stbl, b"stts")
            .filter(|v| word(v, 4) == Some(1) && word(v, 8) == samples)
            .and_then(|v| word(v, 12))
            .filter(|&delta| {
                delta != 0
                    && child(track, b"edts").is_none()
                    && word(tkhd, matrix) == Some(65536)
                    && word(tkhd, matrix + 16) == Some(65536)
            })
            .map(|delta| f64::from(scale) / f64::from(delta))
            .filter(|fps| (1.0..=240.0).contains(fps))
            .unwrap_or_default();
        video = Some((size, duration_ms, fps, uniform));
    }
    let (size, picture_ms, fps, _uniform) =
        video.ok_or("No video track in this MP4. Try Add → Audio.")?;
    // tkhd is only the picture span. A final AAC packet can end after it.
    // Keep the complete movie and let the preview hold the last picture.
    let duration_ms = milliseconds(movie_scale, movie_duration)
        .filter(|ms| has_audio && *ms <= 24 * 60 * 60 * 1000)
        .unwrap_or(picture_ms)
        .max(picture_ms);
    Ok(Info {
        size,
        duration_ms,
        picture_ms,
        #[cfg(target_os = "android")]
        constant_fps: _uniform,
        fps,
        has_audio,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_sizes_are_bounded_and_cannot_jump_sibling_boxes() {
        for n in [0u32, 1, 2, 7, 9, u32::MAX] {
            let mut data = n.to_be_bytes().to_vec();
            data.extend_from_slice(b"moov");
            assert_eq!(boxes(&data).count(), usize::from(n == 0));
            assert!(probe(&data).is_err());
        }
        let mut truncated = vec![0, 0, 0, 1];
        truncated.extend_from_slice(b"moov");
        truncated.extend_from_slice(&u64::MAX.to_be_bytes());
        assert_eq!(boxes(&truncated).count(), 0);
    }
}
