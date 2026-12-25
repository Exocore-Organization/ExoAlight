//! Android review of our own full-screen, opaque, locally paletted GIFs.
//! Each frame is independent, so seeks can skip decompression of earlier frames.
use eframe::egui::{Color32, ColorImage};
use gif::{streaming_decoder::FrameDecoder, DecodeOptions, Decoder, DecodingError, Frame};
use std::{
    fs::File,
    path::{Path, PathBuf},
};

pub(super) struct Reader {
    path: PathBuf,
    size: [usize; 2],
    frames: Box<<Decoder<File> as IntoIterator>::IntoIter>,
    current: Option<Frame<'static>>,
    start_us: i64,
    end_us: i64,
}

impl Reader {
    pub(super) fn open(path: &Path, size: [usize; 2]) -> Result<Self, String> {
        let mut options = DecodeOptions::new();
        options.skip_frame_decoding(true);
        options.check_frame_consistency(true);
        let file = File::open(path).map_err(|e| e.to_string())?;
        let decoder = options.read_info(file).map_err(|e| e.to_string())?;
        let pixels = usize::from(decoder.width()) * usize::from(decoder.height());
        if size.contains(&0) || !(1..=33_554_432).contains(&pixels) {
            return Err("Invalid GIF preview dimensions".into());
        }
        Ok(Self {
            path: path.to_owned(),
            size,
            frames: Box::new(decoder.into_iter()),
            current: None,
            start_us: 0,
            end_us: 0,
        })
    }

    pub(super) fn read(&mut self, us: i64) -> Result<ColorImage, String> {
        let us = us.max(0);
        if us < self.start_us {
            *self = Self::open(&self.path, self.size)?;
        }
        let mut changed = false;
        while us >= self.end_us {
            let frame = match self.frames.next() {
                Some(Ok(frame)) => frame,
                // The project's duration may extend beyond the last GIF tick.
                None | Some(Err(DecodingError::UnexpectedEof)) => break,
                Some(Err(e)) => return Err(e.to_string()),
            };
            if frame.width == 0 || frame.height == 0 {
                return Err("Invalid GIF frame dimensions".into());
            }
            self.start_us = self.end_us;
            self.end_us += i64::from(frame.delay.max(1)) * 10_000;
            self.current = Some(frame);
            changed = true;
        }
        let frame = self.current.as_mut().ok_or("GIF has no complete frames")?;
        if changed {
            FrameDecoder::new(DecodeOptions::new())
                .decode_lzw_encoded_frame(frame)
                .map_err(|e| e.to_string())?;
        }
        let palette = frame
            .palette
            .as_deref()
            .ok_or("Missing GIF frame palette")?;
        let (w, h) = (usize::from(frame.width), usize::from(frame.height));
        let [width, height] = self.size;
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            let row = (2 * y + 1) * h / (2 * height) * w;
            for x in 0..width {
                let col = (2 * x + 1) * w / (2 * width);
                let index = usize::from(frame.buffer[row + col]) * 3;
                let rgb = palette.get(index..index + 3).ok_or("Invalid GIF color")?;
                pixels.push(Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
            }
        }
        Ok(ColorImage::new(self.size, pixels))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_review_scales_seeks_and_holds_last_picture() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("review.gif");
        let mut writer = gif::Encoder::new(File::create(&path).unwrap(), 4, 2, &[]).unwrap();
        for (delay, color) in [(2, Color32::RED), (4, Color32::GREEN), (3, Color32::BLUE)] {
            writer
                .write_frame(&Frame {
                    width: 4,
                    height: 2,
                    palette: Some(vec![0, 0, 0, color.r(), color.g(), color.b()]),
                    buffer: vec![0, 0, 0, 0, 0, 1, 0, 0].into(),
                    delay,
                    ..Default::default()
                })
                .unwrap();
        }
        writer.into_inner().unwrap();
        let mut reader = Reader::open(&path, [2, 1]).unwrap();
        for (us, color) in [
            (0, Color32::RED),
            (19_999, Color32::RED),
            (20_000, Color32::GREEN),
            (60_000, Color32::BLUE),
            (200_000, Color32::BLUE),
            (59_999, Color32::GREEN),
            (0, Color32::RED),
            (200_000, Color32::BLUE),
        ] {
            let image = reader.read(us).unwrap();
            assert_eq!(image.resolution(), [2, 1]);
            assert_eq!(image.pixels(), &[color, Color32::BLACK], "at {us} us");
        }
        drop(reader);
        // A missing trailer should still allow review of complete pictures.
        let file = File::options().write(true).open(&path).unwrap();
        file.set_len(file.metadata().unwrap().len() - 1).unwrap();
        drop(file);
        let mut reader = Reader::open(&path, [2, 1]).unwrap();
        assert_eq!(reader.read(200_000).unwrap().pixels()[0], Color32::BLUE);
    }
}
