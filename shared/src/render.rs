//! Dependency-free RGBA frame primitives for the Linux preview/export pipeline.
//! Frames use straight-alpha RGBA8 storage. Alpha composition uses integer
//! arithmetic, while basic color adjustments operate on gamma-encoded RGB.

use std::fmt;

const MAX_PIXELS: u64 = 67_108_864;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FrameError {
    InvalidDimensions,
    TooLarge,
    WrongBufferLength,
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDimensions => f.write_str("frame width and height must be positive"),
            Self::TooLarge => f.write_str("frame exceeds the configured pixel limit"),
            Self::WrongBufferLength => {
                f.write_str("RGBA buffer length does not match frame dimensions")
            }
        }
    }
}

impl std::error::Error for FrameError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Frame {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Frame {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, FrameError> {
        let bytes = checked_bytes(width, height)?;
        if rgba.len() != bytes {
            return Err(FrameError::WrongBufferLength);
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    pub fn transparent(width: u32, height: u32) -> Result<Self, FrameError> {
        let bytes = checked_bytes(width, height)?;
        Ok(Self {
            width,
            height,
            rgba: vec![0; bytes],
        })
    }

    pub fn solid(width: u32, height: u32, color: [u8; 4]) -> Result<Self, FrameError> {
        let bytes = checked_bytes(width, height)?;
        let mut rgba = vec![0; bytes];
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.copy_from_slice(&color);
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn pixels(&self) -> &[u8] {
        &self.rgba
    }
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.rgba
    }

    /// Composite `source` over this frame at integer coordinates.
    pub fn composite_over(&mut self, source: &Frame, x: i32, y: i32, opacity: u8) {
        if opacity == 0 {
            return;
        }
        let left = i64::from(x).max(0);
        let top = i64::from(y).max(0);
        let right = (i64::from(x) + i64::from(source.width)).min(i64::from(self.width));
        let bottom = (i64::from(y) + i64::from(source.height)).min(i64::from(self.height));
        if right <= left || bottom <= top {
            return;
        }
        for dy in top..bottom {
            let sy = (dy - i64::from(y)) as usize;
            for dx in left..right {
                let sx = (dx - i64::from(x)) as usize;
                let si = (sy * source.width as usize + sx) * 4;
                let di = (dy as usize * self.width as usize + dx as usize) * 4;
                let sa = (u32::from(source.rgba[si + 3]) * u32::from(opacity) + 127) / 255;
                if sa == 0 {
                    continue;
                }
                let da = u32::from(self.rgba[di + 3]);
                let inv = 255 - sa;
                let out_a = sa + (da * inv + 127) / 255;
                for c in 0..3 {
                    let src = u32::from(source.rgba[si + c]);
                    let dst = u32::from(self.rgba[di + c]);
                    let premultiplied = src * sa + (dst * da * inv + 127) / 255;
                    self.rgba[di + c] = ((premultiplied + out_a / 2) / out_a).min(255) as u8;
                }
                self.rgba[di + 3] = out_a.min(255) as u8;
            }
        }
    }

    /// Apply bounded, deterministic color adjustments in place.
    pub fn adjust(&mut self, adjustments: Adjustments) {
        let brightness = adjustments.brightness.clamp(-1.0, 1.0) * 255.0;
        let contrast = (1.0 + adjustments.contrast.clamp(-1.0, 1.0)).max(0.0);
        let saturation = adjustments.saturation.clamp(0.0, 2.0);
        for px in self.rgba.chunks_exact_mut(4) {
            let r = f32::from(px[0]);
            let g = f32::from(px[1]);
            let b = f32::from(px[2]);
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            for (channel, value) in [r, g, b].into_iter().enumerate() {
                let saturated = luma + (value - luma) * saturation;
                let contrasted = (saturated - 127.5) * contrast + 127.5 + brightness;
                px[channel] = contrasted.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    /// Bilinear resize for preview proxies. Export should retain source quality.
    pub fn resize_bilinear(&self, width: u32, height: u32) -> Result<Self, FrameError> {
        checked_bytes(width, height)?;
        if width == self.width && height == self.height {
            return Ok(self.clone());
        }
        let mut output = vec![0u8; width as usize * height as usize * 4];
        let scale_x = self.width as f32 / width as f32;
        let scale_y = self.height as f32 / height as f32;
        for y in 0..height {
            let fy =
                ((y as f32 + 0.5) * scale_y - 0.5).clamp(0.0, self.height.saturating_sub(1) as f32);
            let y0 = fy.floor() as u32;
            let y1 = (y0 + 1).min(self.height - 1);
            let wy = fy - y0 as f32;
            for x in 0..width {
                let fx = ((x as f32 + 0.5) * scale_x - 0.5)
                    .clamp(0.0, self.width.saturating_sub(1) as f32);
                let x0 = fx.floor() as u32;
                let x1 = (x0 + 1).min(self.width - 1);
                let wx = fx - x0 as f32;
                let dst = (y as usize * width as usize + x as usize) * 4;
                for c in 0..4 {
                    let a = f32::from(self.channel(x0, y0, c));
                    let b = f32::from(self.channel(x1, y0, c));
                    let d = f32::from(self.channel(x0, y1, c));
                    let e = f32::from(self.channel(x1, y1, c));
                    let top = a + (b - a) * wx;
                    let bottom = d + (e - d) * wx;
                    output[dst + c] = (top + (bottom - top) * wy).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        Ok(Self {
            width,
            height,
            rgba: output,
        })
    }

    fn channel(&self, x: u32, y: u32, channel: usize) -> u8 {
        self.rgba[(y as usize * self.width as usize + x as usize) * 4 + channel]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adjustments {
    /// Brightness offset in the range -1.0 to 1.0.
    pub brightness: f32,
    /// Contrast offset in the range -1.0 to 1.0.
    pub contrast: f32,
    /// Saturation multiplier in the range 0.0 to 2.0.
    pub saturation: f32,
}

impl Default for Adjustments {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            contrast: 0.0,
            saturation: 1.0,
        }
    }
}

fn checked_bytes(width: u32, height: u32) -> Result<usize, FrameError> {
    if width == 0 || height == 0 {
        return Err(FrameError::InvalidDimensions);
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > MAX_PIXELS {
        return Err(FrameError::TooLarge);
    }
    usize::try_from(pixels.checked_mul(4).ok_or(FrameError::TooLarge)?)
        .map_err(|_| FrameError::TooLarge)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_over_respects_alpha_and_opacity() {
        let mut background = Frame::transparent(1, 1).unwrap();
        let foreground = Frame::solid(1, 1, [255, 0, 0, 255]).unwrap();
        background.composite_over(&foreground, 0, 0, 128);
        assert_eq!(background.pixels(), &[255, 0, 0, 128]);
    }

    #[test]
    fn resize_keeps_dimensions_and_adjustment_default_is_neutral() {
        let mut frame = Frame::solid(2, 2, [80, 100, 120, 255]).unwrap();
        frame.adjust(Adjustments::default());
        let resized = frame.resize_bilinear(4, 4).unwrap();
        assert_eq!((resized.width(), resized.height()), (4, 4));
        assert_eq!(&resized.pixels()[0..3], &[80, 100, 120]);
    }
}
