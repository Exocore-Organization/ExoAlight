//! CPU effects on premultiplied layer pixels. The viewport and raster exporter
//! use the same projection, texture coordinates, light and clip-relative time.
use crate::{
    motion_effects as fx,
    state::{FillMode, Layer, LayerKind},
};
use eframe::egui::{self, ColorImage, TextureId};
use exoalight_shared::project::Effect;
use image::{Rgba, RgbaImage};
type V = [f32; 3];
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(v: V) -> V {
    let length = dot(v, v).sqrt().max(1.0e-6);
    v.map(|x| x / length)
}
fn rgb(e: &Effect, key: &str) -> V {
    let color = e
        .parameters
        .get(key)
        .and_then(|v| v.as_str())
        .and_then(|s| u32::from_str_radix(s.trim_start_matches('#'), 16).ok())
        .unwrap_or(0xffffff);
    let [_, r, g, b] = color.to_be_bytes();
    [r, g, b].map(|x| x as f32 / 255.)
}
fn shade(mut pixel: Rgba<u8>, light: V, gain: f32) -> Rgba<u8> {
    for i in 0..3 {
        pixel[i] = (pixel[i] as f32 * light[i] * gain)
            .clamp(0., pixel[3] as f32)
            .round() as u8;
    }
    pixel
}

fn bump(src: &RgbaImage, e: &Effect, frame: f32) -> RgbaImage {
    let val = |key, d| fx::value(e, key, frame, d);
    let (sin, cos) = val("angle", 135.).to_radians().sin_cos();
    let light = unit([cos, -sin, 0.7]);
    let height = val("height", 4.) / 255.;
    let ambient = val("ambient", 0.4);
    let shine = val("shine", 0.3);
    let tint = rgb(e, "light");
    let (w, h) = src.dimensions();
    let luma = |x: u32, y: u32| {
        let [r, g, b, _] = src[(x.min(w - 1), y.min(h - 1))].0;
        (r as f32 * 0.299 + g as f32 * 0.587 + b as f32 * 0.114) * height
    };
    RgbaImage::from_fn(w, h, |x, y| {
        let n = unit([
            luma(x.saturating_sub(1), y) - luma(x + 1, y),
            luma(x, y.saturating_sub(1)) - luma(x, y + 1),
            1.,
        ]);
        let d = dot(n, light).max(0.);
        shade(src[(x, y)], tint, ambient + d + shine * d.powi(12))
    })
}

fn project(src: &RgbaImage, e: &Effect, frame: f32) -> RgbaImage {
    let get = |k, d| fx::value(e, k, frame, d);
    let pair = |k: &str| {
        e.parameters.get(k).map_or([0.; 2], |v| {
            [0, 1].map(|i| v[i].as_f64().unwrap_or_default() as f32)
        })
    };
    let pyramid = fx::key(e) == "pyramid";
    let axis = get("axis", 0.);
    let rot = [
        (0, 1, axis),
        (2, 0, get("rotY", 0.)),
        (1, 2, get("rotX", 0.)),
        (0, 1, get("rotZ", 0.) - axis),
        (2, 0, get("orientY", 0.)),
        (1, 2, get("orientX", 0.)),
        (0, 1, get("orientZ", 0.)),
    ]
    .map(|(a, b, angle)| (a, b, (-angle.to_radians()).sin_cos()));
    let rotate = |mut p: V| {
        for &(i, j, (s, c)) in &rot {
            (p[i], p[j]) = (c * p[i] - s * p[j], s * p[i] + c * p[j]);
        }
        p
    };
    let (w, h) = src.dimensions();
    let [px, py] = pair("position");
    let size = get("scale", 1.).max(0.01);
    let base = get("base", 0.75).max(0.01);
    let height = get("height", 1.3).max(0.01);
    let slope = base / height;
    let norm = (1. + slope * slope).sqrt();
    let precision = get("precision", 60.).clamp(10., 120.) as usize;
    let perspective = get("perspective", 0.5).clamp(0., 1.) * 0.35;
    let (sa, ca) = get("light", 135.).to_radians().sin_cos();
    let elevation = get("alElev", 100.) * get("lightHeight", 3.) / 300.;
    let light = rotate(unit([ca, -sa, -elevation]));
    let tint = rgb(e, "lightColor");
    let ambient = get("ambient", 0.1);
    let diffuse = get("shading", 0.6);
    let shine = get("shine", 0.3);
    let gloss = get("glossiness", 15.).max(1.);
    let mode = get("lighting", 0.);
    let repeat = [get("texRepeatX", 1.), get("texRepeatY", 1.)];
    let offset = pair("texOffset");
    let mirror = get("texMirror", 0.) > 0.;
    let squeeze = get("squeeze", 0.);
    let crop = get("texCrop", 1.).max(0.05);
    let anchor = if get("texAnchor", 0.) == 0. { 0.5 } else { 0. };
    let (ts, tc) = get("texAngle", 0.).to_radians().sin_cos();
    let tex_mode = get("texMode", 0.);
    let back = get("back", 0.);
    let back_color = rgb(e, "backColor");
    let blank = Rgba([0; 4]);
    let map = |uv: [f32; 2]| {
        let [u, v] = uv.map(|x| x - anchor);
        let uv = [tc * u - ts * v, ts * u + tc * v];
        let tex = [0, 1].map(|i| {
            let t = uv[i] * repeat[i] / crop + offset[i] + anchor;
            if tex_mode == 0. {
                t.clamp(0., 1.)
            } else if mirror {
                1. - (t.rem_euclid(2.) - 1.).abs()
            } else {
                t.rem_euclid(1.)
            }
        });
        src[(
            ((w - 1) as f32 * tex[0]).round() as u32,
            ((h - 1) as f32 * tex[1]).round() as u32,
        )]
    };
    RgbaImage::from_fn(w, h, |i, j| {
        let x = ((2. * (i as f32 + 0.5 - px) / w as f32) - 1.) / size;
        let y = ((2. * (j as f32 + 0.5 - py) / h as f32) - 1.) / size;
        let origin = rotate([x, y, 0.]);
        let ray = rotate([x * perspective, y * perspective, 1.]);
        if !pyramid {
            if ray[2].abs() < 0.0001 || (ray[2] < 0. && back == 0.) {
                return blank;
            }
            let t = -origin[2] / ray[2];
            let u = origin[0] + ray[0] * t;
            let v = origin[1] + ray[1] * t;
            if u.abs() > 1. || v.abs() > 1. || t * perspective <= -1. {
                return blank;
            }
            let mut pixel = map([u * 0.5 + 0.5, v * 0.5 + 0.5]);
            if ray[2] < 0. && back == 2. {
                for k in 0..3 {
                    pixel[k] = (back_color[k] * pixel[3] as f32) as u8;
                }
            }
            return shade(
                pixel,
                tint,
                1. - diffuse * (1. - rotate([0., 0., 1.])[2].abs()),
            );
        }
        // The maximum of the five signed plane distances is a conservative
        // step to a square pyramid. Precision bounds both steps and tolerance.
        let dir = unit(ray);
        let bound = (base * 2. + height).max(1.);
        let mut t = -bound;
        let epsilon = 0.05 / precision as f32;
        for _ in 0..precision {
            let [x, y, z] = [0, 1, 2].map(|i| origin[i] + dir[i] * t);
            let v = (y + height * 0.5) / height;
            let side = (x.abs().max(z.abs()) - base * v) / norm;
            let floor = y - height * 0.5;
            let d = side.max(floor);
            if d <= epsilon {
                let (uv, n) = if floor > side {
                    ([x / (2. * base) + 0.5, z / (2. * base) + 0.5], [0., 1., 0.])
                } else {
                    let (u, n) = if x.abs() > z.abs() {
                        (-z * x.signum(), [x.signum(), -slope, 0.])
                    } else {
                        (x * (-z.signum()), [0., -slope, z.signum()])
                    };
                    let width = if tex_mode == 2. { v.max(0.01) } else { 1. };
                    (
                        [
                            0.5 + u / (2. * base * width) * (1. + squeeze * (2. * v - 1.)),
                            v,
                        ],
                        unit(n),
                    )
                };
                let d = dot(n, light).max(0.);
                let diffuse_light = if mode == 1. {
                    d.sqrt()
                } else if mode == 2. {
                    d * d
                } else {
                    d
                };
                return shade(
                    map(uv),
                    tint,
                    (1. - diffuse) + ambient + diffuse * diffuse_light + shine * d.powf(gloss),
                );
            }
            t += d;
            if t > bound {
                break;
            }
        }
        blank
    })
}

pub fn needed(layer: &Layer) -> bool {
    layer.effects.iter().any(|e| {
        e.enabled
            && e.strength > 0.
            && match fx::key(e) {
                "pyramid" | "flip" | "bumpmap" => true,
                "brightnesscontrast" => {
                    layer.kind == LayerKind::Media
                        || layer.fill_mode != FillMode::Solid
                        || layer.kind == LayerKind::Drawing
                }
                _ => false,
            }
    })
}

pub fn process(src: &mut RgbaImage, layer: &Layer, frame: f32) {
    for e in layer
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0.)
    {
        let next = match fx::key(e) {
            "pyramid" | "flip" => project(src, e, frame),
            "bumpmap" => bump(src, e, frame),
            "brightnesscontrast"
                if layer.kind == LayerKind::Media
                    || layer.fill_mode != FillMode::Solid
                    || layer.kind == LayerKind::Drawing =>
            {
                let b = fx::value(e, "brightness", frame, 0.1);
                let c = fx::value(e, "contrast", frame, 0.3);
                let keep = fx::value(e, "style", frame, 0.) > 0.;
                RgbaImage::from_fn(src.width(), src.height(), |x, y| {
                    let mut pixel = src[(x, y)];
                    let a = pixel[3] as f32;
                    let luma =
                        0.299 * pixel[0] as f32 + 0.587 * pixel[1] as f32 + 0.114 * pixel[2] as f32;
                    for k in 0..3 {
                        let v = pixel[k] as f32;
                        pixel[k] = (v + b * a + c * ((if keep { luma } else { v }) - 0.5 * a))
                            .clamp(0., a) as u8;
                    }
                    pixel
                })
            }
            _ => continue,
        };
        if e.strength >= 1. {
            *src = next;
        } else {
            for (a, b) in src.pixels_mut().zip(next.pixels()) {
                for k in 0..4 {
                    a[k] = (a[k] as f32 + (b[k] as f32 - a[k] as f32) * e.strength).round() as u8;
                }
            }
        }
    }
}

pub fn source(
    ctx: &egui::Context,
    layer: &Layer,
    id: TextureId,
) -> Option<std::sync::Arc<ColorImage>> {
    if id == TextureId::default() {
        return Some(std::sync::Arc::new(ctx.fonts(|f| f.image())));
    }
    let key = egui::Id::unique(("raster-source", id));
    if let Some(tex) = ctx.data(|d| d.get_temp::<std::sync::Arc<ColorImage>>(key)) {
        return Some(tex);
    }
    let src = if layer.kind == LayerKind::Media {
        layer.source.as_deref()
    } else {
        layer.fill_media_source.as_deref()
    }?;
    let im = crate::inspector::decode_fill_source(src).ok()?.to_rgba8();
    let tex = std::sync::Arc::new(ColorImage::from_rgba_unmultiplied(
        [im.width() as usize, im.height() as usize],
        im.as_raw(),
    ));
    ctx.data_mut(|d| d.insert_temp(key, tex.clone()));
    Some(tex)
}
