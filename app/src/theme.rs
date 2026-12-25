use eframe::egui::{self, Color32, FontData, FontFamily, FontId, Stroke};
use std::cell::Cell;

thread_local! { static LIGHT_MODE: Cell<bool> = const { Cell::new(false) }; }

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    System,
}

impl ThemeMode {
    pub fn resolve(self, system_theme: Option<egui::Theme>) -> egui::Theme {
        match self {
            Self::Light => egui::Theme::Light,
            Self::Dark => egui::Theme::Dark,
            Self::System => system_theme.unwrap_or(egui::Theme::Light),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub panel_alt: Color32,
    pub stage: Color32,
    pub viewport: Color32,
    pub tracks: Color32,
    pub mint: Color32,
    pub ink: Color32,
    pub badge_try: Color32,
    pub camera: Color32,
    pub outer: Color32,
    pub canvas: Color32,
    pub panel: Color32,
    pub header: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub nav_active_bg: Color32,
    pub border: Color32,
    pub border_dashed: Color32,
    pub input_bg: Color32,
    pub accent: Color32,
    pub accent_dark: Color32,
    pub accent_soft: Color32,
    pub accent_text: Color32,
    pub segmented_active_bg: Color32,
    pub toggle_on: Color32,
    pub upload_bg: Color32,
    pub upload_hover: Color32,
    pub upload_fg: Color32,
    pub started_lavender: Color32,
    pub started_lavender_desc: Color32,
    pub started_ice: Color32,
    pub started_ice_desc: Color32,
    pub started_arrow_bg: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_dim: Color32,
    pub badge_new_bg: Color32,
    pub badge_new_fg: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub scrim: Color32,
    pub shadow_color: Color32,
    pub avatar_bg: Color32,
    pub text_on_art: Color32,
    pub thumbnail_overlay: Color32,
    pub template_circle_gradients: [[Color32; 2]; 6],
    pub folder_icon: Color32,
    pub marker: Color32,
    pub effect_panel: Color32,
    pub effect_header: Color32,
    pub effect_card: Color32,
    pub effect_surface: Color32,
    pub effect_input: Color32,
    pub effect_border: Color32,
    pub effect_text_muted: Color32,
    pub effect_accent_dark: Color32,
}

pub fn palette() -> Palette {
    palette_for_theme(if LIGHT_MODE.get() {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    })
}

fn palette_for_theme(theme: egui::Theme) -> Palette {
    if theme == egui::Theme::Light {
        Palette {
            panel_alt: Color32::from_rgb(241, 243, 248),
            stage: Color32::from_rgb(255, 255, 255),
            viewport: Color32::from_rgb(230, 234, 241),
            tracks: Color32::from_rgb(245, 247, 252),
            mint: Color32::from_rgb(0, 242, 169),
            ink: Color32::from_rgb(9, 19, 24),
            badge_try: Color32::from_rgb(30, 215, 96),
            camera: Color32::from_rgb(224, 70, 114),
            outer: Color32::from_rgb(244, 246, 250),
            canvas: Color32::from_rgb(244, 246, 250),
            panel: Color32::from_rgb(255, 255, 255),
            header: Color32::from_rgb(255, 255, 255),
            card: Color32::from_rgb(255, 255, 255),
            card_hover: Color32::from_rgb(248, 250, 252),
            surface: Color32::from_rgb(238, 240, 245),
            surface_hover: Color32::from_rgb(229, 232, 240),
            nav_active_bg: Color32::from_rgb(235, 239, 247),
            border: Color32::from_rgb(228, 231, 239),
            border_dashed: Color32::from_rgb(199, 203, 214),
            input_bg: Color32::from_rgb(244, 246, 250),
            accent: Color32::from_rgb(0, 128, 98),
            accent_dark: Color32::from_rgb(0, 201, 139),
            accent_soft: Color32::from_rgba_unmultiplied(0, 242, 169, 36),
            accent_text: Color32::from_rgb(28, 32, 51),
            segmented_active_bg: Color32::from_rgb(28, 32, 51),
            toggle_on: Color32::from_rgb(0, 201, 139),
            upload_bg: Color32::from_rgb(227, 230, 251),
            upload_hover: Color32::from_rgb(213, 217, 247),
            upload_fg: Color32::from_rgb(28, 32, 51),
            started_lavender: Color32::from_rgb(234, 230, 255),
            started_lavender_desc: Color32::from_rgb(63, 68, 92),
            started_ice: Color32::from_rgb(230, 247, 255),
            started_ice_desc: Color32::from_rgb(63, 68, 92),
            started_arrow_bg: Color32::from_rgb(105, 110, 148),
            text: Color32::from_rgb(24, 27, 40),
            text_muted: Color32::from_rgb(99, 106, 126),
            text_dim: Color32::from_rgb(146, 153, 173),
            badge_new_bg: Color32::from_rgb(245, 200, 46),
            badge_new_fg: Color32::from_rgb(28, 32, 51),
            danger: Color32::from_rgb(217, 56, 78),
            danger_soft: Color32::from_rgb(253, 236, 239),
            scrim: Color32::from_rgba_unmultiplied(14, 17, 28, 107),
            shadow_color: Color32::from_rgba_unmultiplied(24, 27, 40, 15),
            avatar_bg: Color32::from_rgb(44, 49, 72),
            text_on_art: Color32::WHITE,
            thumbnail_overlay: Color32::from_rgba_unmultiplied(15, 23, 42, 184),
            template_circle_gradients: template_circle_gradients(),
            folder_icon: Color32::from_rgb(245, 183, 49),
            marker: Color32::from_rgb(205, 63, 91),
            effect_panel: Color32::WHITE,
            effect_header: Color32::WHITE,
            effect_card: Color32::WHITE,
            effect_surface: Color32::from_rgb(238, 240, 245),
            effect_input: Color32::from_rgb(244, 246, 250),
            effect_border: Color32::from_rgb(228, 231, 239),
            effect_text_muted: Color32::from_rgb(99, 106, 126),
            effect_accent_dark: Color32::from_rgb(0, 201, 139),
        }
    } else {
        Palette {
            panel_alt: Color32::from_rgb(22, 25, 35),
            stage: Color32::from_rgb(13, 15, 21),
            viewport: Color32::from_rgb(20, 22, 32),
            tracks: Color32::from_rgb(26, 28, 40),
            mint: Color32::from_rgb(0, 242, 169),
            ink: Color32::from_rgb(9, 19, 24),
            badge_try: Color32::from_rgb(30, 215, 96),
            camera: Color32::from_rgb(224, 70, 114),
            outer: Color32::from_rgb(16, 18, 26),
            canvas: Color32::from_rgb(19, 22, 31),
            panel: Color32::from_rgb(26, 28, 40),
            header: Color32::from_rgb(30, 35, 48),
            card: Color32::from_rgb(40, 44, 64),
            card_hover: Color32::from_rgb(34, 41, 59),
            surface: Color32::from_rgb(42, 46, 65),
            surface_hover: Color32::from_rgb(47, 54, 74),
            nav_active_bg: Color32::from_rgb(35, 43, 62),
            border: Color32::from_rgb(40, 46, 62),
            border_dashed: Color32::from_rgb(57, 68, 94),
            input_bg: Color32::from_rgb(17, 21, 31),
            accent: Color32::from_rgb(0, 242, 169),
            accent_dark: Color32::from_rgb(0, 200, 150),
            accent_soft: Color32::from_rgba_unmultiplied(0, 242, 169, 41),
            accent_text: Color32::from_rgb(9, 19, 24),
            segmented_active_bg: Color32::from_rgb(17, 21, 31),
            toggle_on: Color32::from_rgb(32, 214, 92),
            upload_bg: Color32::from_rgb(37, 44, 68),
            upload_hover: Color32::from_rgb(47, 56, 87),
            upload_fg: Color32::from_rgb(230, 236, 255),
            started_lavender: Color32::from_rgb(36, 33, 58),
            started_lavender_desc: Color32::from_rgb(184, 179, 216),
            started_ice: Color32::from_rgb(22, 42, 53),
            started_ice_desc: Color32::from_rgb(169, 203, 217),
            started_arrow_bg: Color32::from_rgb(59, 69, 99),
            text: Color32::from_rgb(238, 242, 248),
            text_muted: Color32::from_rgb(139, 148, 168),
            text_dim: Color32::from_rgb(107, 116, 138),
            badge_new_bg: Color32::from_rgb(245, 200, 46),
            badge_new_fg: Color32::from_rgb(20, 24, 36),
            danger: Color32::from_rgb(255, 107, 126),
            danger_soft: Color32::from_rgba_unmultiplied(255, 107, 126, 41),
            scrim: Color32::from_rgba_unmultiplied(5, 7, 12, 173),
            shadow_color: Color32::from_rgba_unmultiplied(0, 0, 0, 82),
            avatar_bg: Color32::from_rgb(44, 49, 72),
            text_on_art: Color32::WHITE,
            thumbnail_overlay: Color32::from_rgba_unmultiplied(5, 7, 12, 194),
            template_circle_gradients: template_circle_gradients(),
            folder_icon: Color32::from_rgb(245, 183, 49),
            marker: Color32::from_rgb(227, 93, 115),
            effect_panel: Color32::from_rgb(26, 28, 40),
            effect_header: Color32::from_rgb(30, 35, 48),
            effect_card: Color32::from_rgb(40, 44, 64),
            effect_surface: Color32::from_rgb(42, 46, 65),
            effect_input: Color32::from_rgb(20, 23, 32),
            effect_border: Color32::from_rgba_unmultiplied(255, 255, 255, 15),
            effect_text_muted: Color32::from_rgb(139, 148, 168),
            effect_accent_dark: Color32::from_rgb(0, 200, 150),
        }
    }
}

fn template_circle_gradients() -> [[Color32; 2]; 6] {
    [
        [
            Color32::from_rgb(255, 240, 246),
            Color32::from_rgb(255, 222, 233),
        ],
        [
            Color32::from_rgb(246, 163, 116),
            Color32::from_rgb(143, 84, 118),
        ],
        [
            Color32::from_rgb(82, 70, 88),
            Color32::from_rgb(156, 130, 143),
        ],
        [
            Color32::from_rgb(79, 32, 156),
            Color32::from_rgb(26, 14, 61),
        ],
        [
            Color32::from_rgb(15, 63, 77),
            Color32::from_rgb(0, 166, 124),
        ],
        [
            Color32::from_rgb(28, 32, 51),
            Color32::from_rgb(75, 85, 130),
        ],
    ]
}

pub(crate) fn install_fonts(ctx: &egui::Context) {
    let registration_id = egui::Id::unique("exoalight-fonts-registered");
    let should_install = ctx.data_mut(|data| {
        if data.get_temp::<bool>(registration_id).unwrap_or(false) {
            false
        } else {
            data.insert_temp(registration_id, true);
            true
        }
    });
    if !should_install {
        return;
    }

    ctx.set_fonts(definitions());
}
pub(crate) const TYPEFACES: [(&str, &[u8]); 8] = [
    (
        "Lora",
        include_bytes!("../assets/fonts/Lora-Variable.ttf").as_slice(),
    ),
    (
        "Inter-Regular",
        include_bytes!("../assets/fonts/Inter-Regular.ttf").as_slice(),
    ),
    (
        "Inter-Medium",
        include_bytes!("../assets/fonts/Inter-Medium.ttf").as_slice(),
    ),
    (
        "Inter-SemiBold",
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf").as_slice(),
    ),
    (
        "Inter-Bold",
        include_bytes!("../assets/fonts/Inter-Bold.ttf").as_slice(),
    ),
    (
        "Inter-ExtraBold",
        include_bytes!("../assets/fonts/Inter-ExtraBold.ttf").as_slice(),
    ),
    (
        "JetBrainsMono-Regular",
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf").as_slice(),
    ),
    (
        "JetBrainsMono-SemiBold",
        include_bytes!("../assets/fonts/JetBrainsMono-SemiBold.ttf").as_slice(),
    ),
];

pub(crate) fn definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for (name, data) in TYPEFACES {
        fonts
            .font_data
            .insert(name.to_owned(), FontData::from_static(data).into());
    }

    let proportional_fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let monospace_fallbacks = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    fonts.families.insert(
        FontFamily::Proportional,
        family_with_fallback("Inter-Regular", &proportional_fallbacks),
    );
    for (family, face) in [
        (FontFamily::Name("reading".into()), "Lora"),
        (FontFamily::Name("medium".into()), "Inter-Medium"),
        (FontFamily::Name("semibold".into()), "Inter-SemiBold"),
        (FontFamily::Name("bold".into()), "Inter-Bold"),
        (FontFamily::Name("extrabold".into()), "Inter-ExtraBold"),
    ] {
        fonts
            .families
            .insert(family, family_with_fallback(face, &proportional_fallbacks));
    }
    fonts.families.insert(
        FontFamily::Monospace,
        family_with_fallback("JetBrainsMono-Regular", &monospace_fallbacks),
    );
    fonts.families.insert(
        FontFamily::Name("mono-semibold".into()),
        family_with_fallback("JetBrainsMono-SemiBold", &monospace_fallbacks),
    );
    fonts
}

fn family_with_fallback(face: &str, fallbacks: &[String]) -> Vec<String> {
    std::iter::once(face.to_owned())
        .chain(
            fallbacks
                .iter()
                .filter(|name| name.as_str() != face)
                .cloned(),
        )
        .collect()
}

pub fn font_regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn font_extrabold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("extrabold".into()))
}

pub fn font_mono(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn font_mono_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono-semibold".into()))
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    LIGHT_MODE.set(false);
    apply_visual_palette(ctx, egui::Visuals::dark(), palette());
}

pub fn apply_light(ctx: &egui::Context) {
    install_fonts(ctx);
    LIGHT_MODE.set(true);
    apply_visual_palette(ctx, egui::Visuals::light(), palette());
}

fn apply_visual_palette(ctx: &egui::Context, mut visuals: egui::Visuals, palette: Palette) {
    visuals.panel_fill = palette.panel;
    visuals.window_fill = palette.header;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.extreme_bg_color = palette.outer;
    visuals.faint_bg_color = palette.surface;
    visuals.text_edit_bg_color = Some(palette.input_bg);
    visuals.override_text_color = Some(palette.text);
    visuals.weak_text_color = Some(palette.text_muted);
    visuals.hyperlink_color = palette.accent_dark;
    visuals.warn_fg_color = palette.badge_new_bg;
    visuals.error_fg_color = palette.danger;
    visuals.selection.bg_fill = palette.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, palette.accent_dark);
    visuals.window_shadow.color = palette.shadow_color;
    visuals.popup_shadow.color = palette.shadow_color;
    visuals.widgets.noninteractive.bg_fill = palette.panel;
    visuals.widgets.noninteractive.weak_bg_fill = palette.surface;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.inactive.bg_fill = palette.surface;
    visuals.widgets.inactive.weak_bg_fill = palette.panel;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.hovered.bg_fill = palette.surface_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.active.bg_fill = palette.surface_hover;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.open.bg_fill = palette.nav_active_bg;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, palette.text);
    ctx.set_visuals(visuals);
}

pub fn apply_mode(ctx: &egui::Context, mode: ThemeMode, system_theme: Option<egui::Theme>) {
    match mode.resolve(system_theme) {
        egui::Theme::Light => apply_light(ctx),
        egui::Theme::Dark => apply(ctx),
    }
}

#[cfg(test)]
mod tests {
    use super::{palette_for_theme, ThemeMode};
    use eframe::egui::{self, Color32};

    #[test]
    fn palettes_keep_semantic_surfaces_and_accents_distinct() {
        let light = palette_for_theme(egui::Theme::Light);
        assert_eq!(light.outer, Color32::from_rgb(244, 246, 250));
        assert_eq!(light.card, Color32::WHITE);
        assert_eq!(light.started_lavender, Color32::from_rgb(234, 230, 255));
        assert_eq!(light.upload_bg, Color32::from_rgb(227, 230, 251));

        let dark = palette_for_theme(egui::Theme::Dark);
        assert_eq!(dark.outer, Color32::from_rgb(16, 18, 26));
        assert_eq!(dark.panel, Color32::from_rgb(26, 28, 40));
        assert_eq!(dark.card, Color32::from_rgb(40, 44, 64));
        assert_eq!(dark.upload_bg, Color32::from_rgb(37, 44, 68));
        assert_eq!(dark.started_ice, Color32::from_rgb(22, 42, 53));
        assert_eq!(dark.effect_panel, Color32::from_rgb(26, 28, 40));
        assert_eq!(dark.effect_header, Color32::from_rgb(30, 35, 48));
        assert_eq!(dark.effect_card, Color32::from_rgb(40, 44, 64));
        assert_eq!(dark.effect_surface, Color32::from_rgb(42, 46, 65));
        assert_eq!(dark.effect_input, Color32::from_rgb(20, 23, 32));
        assert_eq!(dark.effect_accent_dark, Color32::from_rgb(0, 200, 150));
        assert_ne!(dark.text, Color32::WHITE);
        assert_ne!(dark.surface, Color32::WHITE);
    }

    #[test]
    fn system_theme_mode_resolves_light_dark_and_missing_preferences() {
        assert_eq!(
            ThemeMode::System.resolve(Some(egui::Theme::Dark)),
            egui::Theme::Dark
        );
        assert_eq!(
            ThemeMode::System.resolve(Some(egui::Theme::Light)),
            egui::Theme::Light
        );
        assert_eq!(ThemeMode::System.resolve(None), egui::Theme::Light);
        assert_eq!(
            ThemeMode::Light.resolve(Some(egui::Theme::Dark)),
            egui::Theme::Light
        );
        assert_eq!(
            ThemeMode::Dark.resolve(Some(egui::Theme::Light)),
            egui::Theme::Dark
        );
    }
}
