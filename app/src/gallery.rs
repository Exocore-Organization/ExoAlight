//! Offline still frames from the project's effect catalog. See scripts/pack-effect-art.py.
use eframe::egui::{self, Color32, Pos2, Rect};
use std::collections::HashMap;

fn artwork() -> &'static HashMap<&'static str, &'static [u8]> {
    static ART: std::sync::OnceLock<HashMap<&str, &[u8]>> = std::sync::OnceLock::new();
    ART.get_or_init(|| {
        let mut bytes = include_bytes!("../assets/effect-art.bin").as_slice();
        let mut map = HashMap::new();
        map.insert(
            "magnetic-illit",
            include_bytes!("../assets/magnetic.jpg").as_slice(),
        );
        while !bytes.is_empty() {
            let n = u16::from_le_bytes(bytes[..2].try_into().unwrap()) as usize;
            let size = u32::from_le_bytes(bytes[2..6].try_into().unwrap()) as usize;
            let (name, rest) = bytes[6..].split_at(n);
            let (image, rest) = rest.split_at(size);
            map.insert(std::str::from_utf8(name).unwrap(), image);
            bytes = rest;
        }
        map
    })
}

pub fn tile(ui: &egui::Ui, rect: Rect, key: &str, category: &str, banner: bool) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let key = if banner {
        match category {
            "color" => "brightnesscontrast",
            "drawing" => "electricedges",
            "blur" => "directionalblur",
            "distort" => "wavewarp",
            "procedural" => "starfield",
            "3d" => "cube",
            "move" => "swing",
            "repeat" => "radialrepeat",
            "key" => "chromakey",
            "opacity" => "dissolve",
            "text" => "texttransform",
            _ => "echo",
        }
    } else {
        key
    };
    let id = egui::Id::unique(("effect-art", key));
    let tex = ui
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .or_else(|| {
            let image = image::load_from_memory(artwork().get(key)?)
                .ok()?
                .to_rgba8();
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                image.as_raw(),
            );
            let texture = ui
                .ctx()
                .load_texture(key, image, egui::TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
            Some(texture)
        });
    let Some(tex) = tex else { return };
    let half = (rect.height() / rect.width().max(1.)).min(1.) * 0.5;
    let uv = Rect::from_min_max(Pos2::new(0., 0.5 - half), Pos2::new(1., 0.5 + half));
    ui.painter()
        .add(egui::epaint::RectShape::filled(rect, 5., Color32::WHITE).with_texture(tex.id(), uv));
    if banner {
        ui.painter()
            .rect_filled(rect, 5., Color32::from_black_alpha(132));
    }
}

#[test]
fn every_effect_has_decodable_offline_art() {
    let catalog = exoalight_shared::effects::EffectCatalog::bundled().unwrap();
    for def in catalog.definitions {
        let img = image::load_from_memory(artwork()[def.key.as_str()])
            .unwrap_or_else(|e| panic!("{}: {e}", def.key));
        assert!(img.width() > 8 && img.height() > 8, "{}", def.key);
    }
}
