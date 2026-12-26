//! GIF media loops on the layer clock. Keep only the decoder canvas and current picture.
use eframe::egui::ColorImage;
use image::{AnimationDecoder, ImageDecoder};
use std::{io::Cursor, sync::Arc};

pub(super) struct Animation {
    data: Arc<[u8]>,
    size: [u32; 2],
    fps: f64,
    frames: image::Frames<'static>,
    start: u64,
    end: u64,
    period: Option<u64>,
    current: Option<ColorImage>,
}

fn open(data: Arc<[u8]>) -> Result<image::Frames<'static>, String> {
    let decoder =
        image::codecs::gif::GifDecoder::new(Cursor::new(data)).map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    crate::media::validate_dimensions(w, h)?;
    if u64::from(w) * u64::from(h) > 8_388_608 {
        return Err("Animated GIF exceeds 8 megapixels".into());
    }
    Ok(decoder.into_frames())
}

impl Animation {
    pub(super) fn new(data: Vec<u8>, size: [u32; 2], fps: f64) -> Result<Self, String> {
        let data: Arc<[u8]> = data.into();
        Ok(Self {
            frames: open(data.clone())?,
            data,
            size,
            fps,
            start: 0,
            end: 0,
            period: None,
            current: None,
        })
    }
    pub(super) fn read(&mut self, frame: u64) -> Result<ColorImage, String> {
        let mut at = (frame as f64 * 1000. / self.fps).round() as u64;
        if let Some(period) = self.period {
            at %= period;
        }
        if at < self.start {
            self.frames = open(self.data.clone())?;
            self.end = 0;
        }
        while at >= self.end {
            let Some(item) = self.frames.next() else {
                if self.end == 0 {
                    return Err("Empty animated GIF".into());
                }
                self.period = Some(self.end);
                at %= self.end;
                self.frames = open(self.data.clone())?;
                self.end = 0;
                continue;
            };
            let item = item.map_err(|e| e.to_string())?;
            let (num, den) = item.delay().numer_denom_ms();
            self.start = self.end;
            self.end += u64::from((num / den.max(1)).max(10));
            if self.end > at {
                let mut pixels = item.into_buffer();
                let [w, h] = self.size;
                if pixels.dimensions() != (w, h) {
                    pixels = image::imageops::resize(
                        &pixels,
                        w,
                        h,
                        image::imageops::FilterType::Triangle,
                    );
                }
                self.current = Some(ColorImage::from_rgba_unmultiplied(
                    [w as usize, h as usize],
                    pixels.as_raw(),
                ));
            }
        }
        self.current
            .clone()
            .ok_or_else(|| "Missing GIF frame".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variable_delays_loop_after_extension_and_seek_backward() {
        let mut data = Vec::new();
        {
            let mut writer = gif::Encoder::new(&mut data, 1, 1, &[255, 0, 0, 0, 255, 0]).unwrap();
            for (index, delay) in [(0, 10), (1, 20)] {
                writer
                    .write_frame(&gif::Frame {
                        width: 1,
                        height: 1,
                        delay,
                        buffer: std::borrow::Cow::Owned(vec![index]),
                        ..Default::default()
                    })
                    .unwrap();
            }
        }
        let mut gif = Animation::new(data, [1, 1], 30.).unwrap();
        for (frame, red) in [
            (0, true),
            (2, true),
            (3, false),
            (8, false),
            (9, true),
            (12, false),
            (180, true),
            (182, true),
            (11, true),
            (7, false),
            (0, true),
        ] {
            assert_eq!(
                gif.read(frame).unwrap().pixels()[0].r() == 255,
                red,
                "frame {frame}"
            );
        }
    }
}
