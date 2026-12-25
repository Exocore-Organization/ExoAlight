//! Convert a single composited RGBA frame to limited-range BT.601 I420.
//! Keep these pixel loops in the optimized raster crate, including debug APKs.
use rayon::prelude::*;

/// Replicate the last column or row when the source dimensions are odd.
pub fn yuv(image: &image::RgbaImage, out: &mut [u8]) {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let width = (w + 1) & !1;
    let height = (h + 1) & !1;
    let (y, chroma) = out.split_at_mut(width * height);
    let (u, v) = chroma.split_at_mut(width * height / 4);
    let convert = |(pair, ((ys, us), vs)): (usize, ((&mut [u8], &mut [u8]), &mut [u8]))| {
        let pixels = image.as_raw();
        let rows = [2 * pair, (2 * pair + 1).min(h - 1)]
            .map(|row| &pixels[row * w * 4..(row + 1) * w * 4]);
        for col in (0..width).step_by(2) {
            let (mut r, mut g, mut b) = (0, 0, 0);
            for (row, src) in rows.iter().enumerate() {
                for dx in 0..2 {
                    let offset = (col + dx).min(w - 1) * 4;
                    let p = &src[offset..offset + 3];
                    let (red, green, blue) = (p[0] as i32, p[1] as i32, p[2] as i32);
                    ys[row * width + col + dx] =
                        (((66 * red + 129 * green + 25 * blue + 128) >> 8) + 16) as u8;
                    r += red;
                    g += green;
                    b += blue;
                }
            }
            us[col / 2] = (((-38 * r - 74 * g + 112 * b + 512) >> 10) + 128) as u8;
            vs[col / 2] = (((112 * r - 94 * g - 18 * b + 512) >> 10) + 128) as u8;
        }
    };
    if let Some(pool) = super::pool().filter(|_| width * height >= 256 * 256) {
        pool.install(|| {
            y.par_chunks_mut(width * 2)
                .zip(u.par_chunks_mut(width / 2))
                .zip(v.par_chunks_mut(width / 2))
                .enumerate()
                .for_each(convert)
        });
    } else {
        y.chunks_mut(width * 2)
            .zip(u.chunks_mut(width / 2))
            .zip(v.chunks_mut(width / 2))
            .enumerate()
            .for_each(convert);
    }
}
