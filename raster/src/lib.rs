//! CPU composition for the editor's existing epaint meshes. Workers own disjoint
//! strips of one output frame and visit triangles in their original paint order.
pub mod video;
use epaint::{
    emath::{Pos2, Rect, Vec2},
    ClippedPrimitive, ColorImage, Primitive, TextureId, Vertex,
};
use image::RgbaImage;
use rayon::prelude::*;
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

pub type Textures = HashMap<TextureId, Arc<ColorImage>>;

fn pool() -> Option<&'static rayon::ThreadPool> {
    static WORKERS: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();
    WORKERS
        .get_or_init(|| {
            let n = std::thread::available_parallelism()
                .ok()?
                .get()
                .saturating_sub(1)
                .min(4);
            if n < 2 {
                return None;
            }
            rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .thread_name(|i| format!("exo-raster-{i}"))
                .build()
                .ok()
        })
        .as_ref()
}

pub fn compose(
    image: &mut RgbaImage,
    bg: [u8; 4],
    items: &[ClippedPrimitive],
    textures: &Textures,
) -> Result<(), String> {
    let width = image.width() as usize;
    let height = image.height() as usize;
    if width == 0 || height == 0 {
        return Err("Empty export canvas".into());
    }
    let stride = width * 4;
    let draw = |y: usize, pixels: &mut [u8]| -> Result<(), String> {
        let bounds = Rect::from_min_max(
            Pos2::new(0., y as f32),
            Pos2::new(width as f32, (y + pixels.len() / stride) as f32),
        );
        for p in pixels.chunks_exact_mut(4) {
            p.copy_from_slice(&bg);
        }
        for item in items {
            let Primitive::Mesh(mesh) = &item.primitive else {
                continue;
            };
            let clip = item.clip_rect.intersect(bounds);
            if !clip.is_positive() {
                continue;
            }
            let texture = textures
                .get(&mesh.texture_id)
                .ok_or("Missing paint texture")?;
            for tri in mesh.indices.chunks_exact(3) {
                let v = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize]);
                triangle(pixels, stride, y, texture, clip, v);
            }
        }
        // Epaint uses premultiplied colors. Encoders expect straight RGBA.
        for p in pixels.chunks_exact_mut(4) {
            let a = u32::from(p[3]);
            if a != 0 && a != 255 {
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        Ok(())
    };
    if let Some(pool) = (width * height >= 256 * 256).then(pool).flatten() {
        let rows = height.div_ceil(pool.current_num_threads() * 2);
        pool.install(|| {
            image
                .as_mut()
                .par_chunks_mut(stride * rows)
                .enumerate()
                .try_for_each(|(i, pixels)| draw(i * rows, pixels))
        })
    } else {
        draw(0, image.as_mut())
    }
}

pub fn raster(image: &mut RgbaImage, texture: &ColorImage, clip: Rect, vertices: [Vertex; 3]) {
    let bounds = Rect::from_min_size(
        Pos2::ZERO,
        Vec2::new(image.width() as f32, image.height() as f32),
    );
    let stride = image.width() as usize * 4;
    triangle(
        image.as_mut(),
        stride,
        0,
        texture,
        clip.intersect(bounds),
        vertices,
    )
}

// Pixel centers and a half-open edge rule keep shared edges from double blending.
fn triangle(
    pixels: &mut [u8],
    stride: usize,
    y0: usize,
    texture: &ColorImage,
    clip: Rect,
    vertices: [Vertex; 3],
) {
    let [a, mut b, mut c] = vertices;
    let cross = |u: Vec2, v: Vec2| u.x * v.y - u.y * v.x;
    let mut det = cross(b.pos - a.pos, c.pos - a.pos);
    if det.abs() < 1e-6 {
        return;
    }
    if det < 0. {
        std::mem::swap(&mut b, &mut c);
        det = -det;
    }
    let min = a.pos.min(b.pos).min(c.pos).max(clip.min);
    let max = a.pos.max(b.pos).max(c.pos).min(clip.max);
    if min.x >= max.x || min.y >= max.y {
        return;
    }
    let edges = [c.pos - b.pos, a.pos - c.pos, b.pos - a.pos];
    let include = edges.map(|e| e.y < 0. || (e.y == 0. && e.x > 0.));
    let inside = |d: f32, i: usize| d > 0. || (d == 0. && include[i]);
    let (tw, th) = (texture.width(), texture.height());
    if tw == 0 || th == 0 {
        return;
    }
    let texels: &[[u8; 4]] = bytemuck::cast_slice(texture.pixels());
    let [ca, cb, cc] = [a, b, c].map(|v| v.color.to_array());
    let white = ca == [255; 4] && cb == ca && cc == ca;
    // Filled epaint shapes use the atlas white texel. Fully covered solid
    // pixels need no UV interpolation, texture lookup or blending.
    let solid = ca == cb
        && ca == cc
        && ca[3] == 255
        && a.uv == Pos2::ZERO
        && b.uv == Pos2::ZERO
        && c.uv == Pos2::ZERO
        && texels[0] == [255; 4];
    let left = min.x.floor() as usize;
    for y in min.y.floor() as usize..max.y.ceil() as usize {
        let row = (y - y0) * stride;
        let line = &mut pixels[row + left * 4..row + max.x.ceil() as usize * 4];
        for (i, dst) in line.chunks_exact_mut(4).enumerate() {
            let px = (left + i) as f32 + 0.5;
            let py = y as f32 + 0.5;
            let edge = |e: Vec2, p: Pos2| e.x * (py - p.y) - e.y * (px - p.x);
            let u = edge(edges[0], b.pos);
            let v = edge(edges[1], c.pos);
            let w = edge(edges[2], a.pos);
            if !inside(u, 0) || !inside(v, 1) || !inside(w, 2) {
                continue;
            }
            if solid {
                dst.copy_from_slice(&ca);
                continue;
            }
            let (u, v, w) = (u / det, v / det, w / det);
            let tx = (((a.uv.x * u + b.uv.x * v + c.uv.x * w) * tw as f32) as usize).min(tw - 1);
            let ty = (((a.uv.y * u + b.uv.y * v + c.uv.y * w) * th as f32) as usize).min(th - 1);
            let sample = texels[ty * tw + tx];
            if white && sample[3] == 255 {
                dst.copy_from_slice(&sample);
                continue;
            }
            let color = |i: usize| {
                (ca[i] as f32 * u + cb[i] as f32 * v + cc[i] as f32 * w) * sample[i] as f32 / 255.
            };
            let inv = 1. - color(3) / 255.;
            for i in 0..4 {
                dst[i] = (color(i) + dst[i] as f32 * inv).round() as u8;
            }
        }
    }
}

/// Read into aligned Color32 storage. Opaque decoder frames need neither
/// a second allocation nor per-channel conversion.
pub fn read_rgba(
    size: [usize; 2],
    reader: &mut impl std::io::Read,
    frames: u64,
) -> std::io::Result<ColorImage> {
    let len = size[0]
        .checked_mul(size[1])
        .ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut pixels = bytemuck::allocation::try_zeroed_vec::<epaint::Color32>(len)
        .map_err(|_| std::io::ErrorKind::OutOfMemory)?;
    let bytes = bytemuck::cast_slice_mut(&mut pixels);
    for _ in 0..frames {
        reader.read_exact(bytes)?;
    }
    for pixel in bytes.chunks_exact_mut(4) {
        if pixel[3] != 255 {
            let premultiplied =
                epaint::Color32::from_rgba_unmultiplied(pixel[0], pixel[1], pixel[2], pixel[3]);
            pixel.copy_from_slice(&premultiplied.to_array());
        }
    }
    Ok(ColorImage::new(size, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use epaint::{Color32, Mesh};
    #[test]
    fn decoder_handles_alpha_and_short_reads() {
        let data = [0, 0, 0, 0, 120, 55, 33, 127, 231, 44, 99, 255, 3, 4, 5, 255];
        let img = read_rgba([2, 1], &mut data.as_slice(), 2).unwrap();
        assert_eq!(img, ColorImage::from_rgba_unmultiplied([2, 1], &data[8..]));
        let img = read_rgba([2, 1], &mut data.as_slice(), 1).unwrap();
        assert_eq!(img, ColorImage::from_rgba_unmultiplied([2, 1], &data[..8]));
        assert!(read_rgba([2, 1], &mut data[..7].as_ref(), 1).is_err());
    }

    #[test]
    fn strips_preserve_shared_edges_clipping_and_order() {
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(373., 259.));
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(full, Color32::RED);
        mesh.add_colored_rect(
            full.shrink(32.),
            Color32::from_rgba_unmultiplied(0, 0, 255, 128),
        );
        let item = ClippedPrimitive {
            clip_rect: full.shrink(2.),
            primitive: Primitive::Mesh(mesh),
        };
        let mut textures = Textures::new();
        textures.insert(
            TextureId::default(),
            Arc::new(ColorImage::new([1, 1], vec![Color32::WHITE])),
        );
        let mut image = RgbaImage::new(373, 259);
        compose(&mut image, [0; 4], &[item], &textures).unwrap();
        for (x, y, p) in image.enumerate_pixels() {
            let expected = if !(2..371).contains(&x) || !(2..257).contains(&y) {
                [0; 4]
            } else if (32..341).contains(&x) && (32..227).contains(&y) {
                [127, 0, 128, 255]
            } else {
                [255, 0, 0, 255]
            };
            assert_eq!(p.0, expected, "pixel {x},{y}");
        }
    }
}
