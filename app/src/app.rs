mod composition;
mod connect;
mod home;
mod library;
mod preferences;
pub(crate) use home::LESSONS;
pub(crate) use library::cover;
mod leave;
mod output;
mod remote;
use crate::state::{EditorState, InspectorTab, ProjectPage};
use crate::{inspector, state, theme, timeline, viewport, widgets};
use eframe::egui::{self, Color32, RichText, Vec2};
use exoalight_shared::project::Project;
pub(crate) use output::element;
use std::path::PathBuf;
use std::time::Instant;

struct EditorPanelWidths {
    left_rail: f32,
    right_rail: f32,
    inspector_min: f32,
    inspector_max: f32,
    inspector_default: f32,
}

const MOBILE_LAYOUT_BREAKPOINT: f32 = 600.0;
const HOME_MOBILE_BREAKPOINT: f32 = 767.0;
const TABLET_LAYOUT_BREAKPOINT: f32 = 1023.0;
const SIDEBAR_AUTO_COLLAPSE_BREAKPOINT: f32 = 1200.0;
const SIDEBAR_EXPANDED_WIDTH: f32 = 244.0;
const SIDEBAR_COLLAPSED_WIDTH: f32 = 76.0;
const CONTENT_MAX_WIDTH: f32 = 1180.0;
const CONTENT_SIDE_PADDING: [f32; 3] = [26.0, 22.0, 10.0];
const TEMPLATE_CIRCLE_ITEM_WIDTH: f32 = 82.0;
const TEMPLATE_CIRCLE_ITEM_HEIGHT: f32 = 120.0;
const TEMPLATE_CIRCLE_RING_LEFT: f32 = 5.0;
const TEMPLATE_CIRCLE_RING_RIGHT: f32 = 77.0;
const MOBILE_TEMPLATE_RAIL_PADDING: f32 = 12.0;
const MOBILE_TEMPLATE_RIGHT_PADDING: f32 = 4.0;
const MOBILE_TEMPLATE_EDGE_SAFETY: f32 = 1.0;

pub(crate) fn is_mobile_layout(width: f32) -> bool {
    width <= MOBILE_LAYOUT_BREAKPOINT
}

fn is_home_mobile_layout(width: f32) -> bool {
    width <= HOME_MOBILE_BREAKPOINT
}

fn content_side_padding(viewport_width: f32) -> f32 {
    if viewport_width <= HOME_MOBILE_BREAKPOINT {
        CONTENT_SIDE_PADDING[2]
    } else if viewport_width <= TABLET_LAYOUT_BREAKPOINT {
        CONTENT_SIDE_PADDING[1]
    } else {
        CONTENT_SIDE_PADDING[0]
    }
}

fn content_layout_widths(available_width: f32, viewport_width: f32) -> (f32, f32, f32, f32) {
    let container_width = available_width.min(CONTENT_MAX_WIDTH);
    let centering_padding = ((available_width - container_width) * 0.5).max(0.0);
    let side_padding = content_side_padding(viewport_width).min(container_width * 0.5);
    let inner_width = (container_width - side_padding * 2.0).max(0.0);
    (
        container_width,
        centering_padding,
        side_padding,
        inner_width,
    )
}

fn desktop_header_control_rects(
    header_rect: egui::Rect,
    viewport_width: f32,
    search_width: f32,
    upload_width: f32,
) -> (egui::Rect, egui::Rect, egui::Rect) {
    let (container_width, centering_padding, side_padding, _) =
        content_layout_widths(header_rect.width(), viewport_width);
    let container_left = header_rect.left() + centering_padding;
    let content_left = container_left + side_padding;
    let content_right = container_left + container_width - side_padding;
    let center_y = header_rect.center().y;
    let search_rect = egui::Rect::from_center_size(
        egui::Pos2::new(content_left + search_width * 0.5, center_y),
        Vec2::new(search_width, 40.0),
    );
    let menu_rect = egui::Rect::from_center_size(
        egui::Pos2::new(content_right - 19.0, center_y),
        Vec2::splat(38.0),
    );
    let upload_rect = egui::Rect::from_center_size(
        egui::Pos2::new(menu_rect.left() - 10.0 - upload_width * 0.5, center_y),
        Vec2::new(upload_width, 38.0),
    );
    (search_rect, upload_rect, menu_rect)
}

fn sidebar_collapsed_by_default(width: f32) -> bool {
    width < SIDEBAR_AUTO_COLLAPSE_BREAKPOINT
}

fn sidebar_collapsed_for_width(width: f32, manual_override: Option<bool>) -> bool {
    manual_override.unwrap_or_else(|| sidebar_collapsed_by_default(width))
}

fn mobile_template_layout(available_width: f32) -> (usize, f32) {
    let max_visible_items =
        ((available_width - MOBILE_TEMPLATE_RAIL_PADDING - TEMPLATE_CIRCLE_RING_RIGHT)
            / TEMPLATE_CIRCLE_ITEM_WIDTH)
            .floor()
            .max(0.0) as usize
            + 1;
    for visible_items in (1..=max_visible_items).rev() {
        let count = visible_items as f32;
        let gap = ((available_width - MOBILE_TEMPLATE_RAIL_PADDING - TEMPLATE_CIRCLE_RING_LEFT)
            / count
            - TEMPLATE_CIRCLE_ITEM_WIDTH)
            .max(0.0)
            + MOBILE_TEMPLATE_EDGE_SAFETY;
        let max_gap = if visible_items == 1 {
            f32::INFINITY
        } else {
            (available_width
                - MOBILE_TEMPLATE_RAIL_PADDING
                - TEMPLATE_CIRCLE_RING_RIGHT
                - MOBILE_TEMPLATE_RIGHT_PADDING)
                / (count - 1.0)
                - TEMPLATE_CIRCLE_ITEM_WIDTH
        };
        if gap <= max_gap {
            return (visible_items, gap);
        }
    }
    (1, 0.0)
}

fn project_grid_layout(available_width: f32, mobile: bool) -> (usize, f32, f32) {
    let gap = if mobile { 12.0 } else { 16.0 };
    let columns = if mobile {
        1
    } else {
        (((available_width + gap) / (305.0 + gap)).floor() as usize).clamp(1, 3)
    };
    let card_width = (available_width - gap * columns.saturating_sub(1) as f32) / columns as f32;
    (columns, gap, card_width)
}

fn started_grid_layout(available_width: f32, mobile: bool) -> (usize, f32, f32) {
    let gap = if mobile { 12.0 } else { 18.0 };
    let columns = if mobile {
        1
    } else {
        (((available_width + gap) / (280.0 + gap)).floor() as usize).clamp(1, 2)
    };
    let card_width = (available_width - gap * columns.saturating_sub(1) as f32) / columns as f32;
    (columns, gap, card_width)
}

const LIBRARY_NAV: [(ProjectPage, &str, MobileNavIcon); 4] = [
    (ProjectPage::Home, "Home", MobileNavIcon::Home),
    (
        ProjectPage::Tutorials,
        "Tutorials",
        MobileNavIcon::Tutorials,
    ),
    (
        ProjectPage::Templates,
        "Templates",
        MobileNavIcon::Templates,
    ),
    (ProjectPage::Projects, "Projects", MobileNavIcon::Projects),
];

fn draw_desktop_navigation(
    ui: &mut egui::Ui,
    page: &mut ProjectPage,
    collapsed_target: &mut bool,
    collapse_progress: f32,
    settings_open: &mut bool,
    create_dialog: &mut bool,
    project_count: usize,
) {
    let palette = theme::palette();
    let area = ui.available_rect_before_wrap();
    let collapsed = collapse_progress >= 0.99;
    let label_alpha = (1.0 - collapse_progress / 0.25).clamp(0.0, 1.0);
    let compact = area.height() < 440.0;
    let padding = egui::lerp(14.0..=10.0, collapse_progress);
    let inner_width = (area.width() - padding * 2.0).max(44.0);
    let top_padding = if compact { 6.0 } else { 18.0 };
    let header_height = if collapsed {
        64.0
    } else if compact {
        38.0
    } else {
        30.0
    };
    let create_height = if compact { 48.0 } else { 44.0 };
    let nav_gap = if compact { 8.0 } else { 16.0 };
    let settings_height = if compact { 40.0 } else { 42.0 };
    let profile_height = if collapsed {
        if compact {
            42.0
        } else {
            48.0
        }
    } else if compact {
        54.0
    } else {
        54.0
    };
    let footer_height = settings_height + 8.0 + profile_height + 8.0;

    let painter = ui.painter_at(area);
    painter.rect_filled(area, 0.0, palette.panel);
    painter.line_segment(
        [area.right_top(), area.right_bottom()],
        egui::Stroke::new(1.0, palette.border),
    );

    ui.add_space(top_padding);
    let (header_rect, _) =
        ui.allocate_exact_size(Vec2::new(inner_width, header_height), egui::Sense::hover());
    draw_sidebar_header(
        ui,
        header_rect,
        collapsed,
        collapse_progress,
        label_alpha,
        collapsed_target,
    );
    ui.add_space(if collapsed {
        8.0
    } else if compact {
        8.0
    } else {
        14.0
    });

    let (create_slot, _) =
        ui.allocate_exact_size(Vec2::new(inner_width, create_height), egui::Sense::hover());
    draw_sidebar_create_button(ui, create_slot, collapse_progress, collapsed, create_dialog);
    ui.add_space(nav_gap);

    let nav_height = (ui.available_height() - footer_height).max(0.0);
    let (nav_rect, _) =
        ui.allocate_exact_size(Vec2::new(inner_width, nav_height), egui::Sense::hover());
    ui.scope_builder(egui::UiBuilder::new().max_rect(nav_rect), |ui| {
        ui.set_width(nav_rect.width());
        egui::ScrollArea::vertical()
            .id_salt("library-sidebar-nav")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.set_width(nav_rect.width());
                ui.spacing_mut().item_spacing.y = 4.0;
                for (target_page, label, icon) in LIBRARY_NAV {
                    if draw_sidebar_nav_item(
                        ui,
                        page,
                        target_page,
                        label,
                        icon,
                        collapsed,
                        collapse_progress,
                        label_alpha,
                    ) {
                        *page = target_page;
                    }
                }
            });
    });

    let (settings_rect, _) = ui.allocate_exact_size(
        Vec2::new(inner_width, settings_height),
        egui::Sense::hover(),
    );
    if draw_sidebar_settings_button(ui, settings_rect, collapsed, collapse_progress, label_alpha) {
        *settings_open = true;
    }
    ui.add_space(8.0);
    let (profile_rect, _) =
        ui.allocate_exact_size(Vec2::new(inner_width, profile_height), egui::Sense::hover());
    draw_sidebar_profile(
        ui,
        profile_rect,
        collapsed,
        collapse_progress,
        label_alpha,
        project_count,
    );
}

fn sidebar_text_color(color: Color32, alpha: f32) -> Color32 {
    color_with_opacity(color, alpha)
}

fn color_with_opacity(color: Color32, opacity: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (color.a() as f32 * opacity).round() as u8,
    )
}

fn draw_sidebar_header(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    collapsed: bool,
    collapse_progress: f32,
    label_alpha: f32,
    collapsed_target: &mut bool,
) {
    let palette = theme::palette();
    let painter = ui.painter().clone();
    let brand_center = egui::Pos2::new(
        if collapsed {
            rect.center().x
        } else {
            rect.left() + 14.0
        },
        if collapsed {
            rect.top() + 13.0
        } else {
            rect.center().y
        },
    );
    widgets::paint_icon(
        &painter,
        widgets::Icon::Brand,
        egui::Rect::from_center_size(brand_center, Vec2::splat(25.0)),
        palette.text,
    );
    if !collapsed {
        painter.text(
            egui::Pos2::new(rect.left() + 36.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "ExoAlight",
            theme::font_extrabold(18.0),
            sidebar_text_color(palette.text, label_alpha),
        );
    }

    let toggle_rect = egui::Rect::from_center_size(
        egui::Pos2::new(
            if collapsed {
                rect.center().x
            } else {
                rect.right() - 15.0
            },
            if collapsed {
                rect.top() + 49.0
            } else {
                rect.center().y
            },
        ),
        Vec2::splat(30.0),
    );
    let response = ui.interact(
        toggle_rect,
        ui.make_persistent_id("sidebar-toggle"),
        egui::Sense::click(),
    );
    if response.hovered() {
        painter.rect_filled(toggle_rect, 8.0, palette.surface_hover);
    }
    if response.has_focus() {
        painter.rect_stroke(
            toggle_rect,
            8.0,
            egui::Stroke::new(1.5, palette.accent),
            egui::StrokeKind::Inside,
        );
    }

    let angle = collapse_progress * std::f32::consts::PI;
    let (sin, cos) = angle.sin_cos();
    let rotate = |offset: Vec2| {
        egui::Pos2::new(
            toggle_rect.center().x + offset.x * cos - offset.y * sin,
            toggle_rect.center().y + offset.x * sin + offset.y * cos,
        )
    };
    painter.line_segment(
        [rotate(Vec2::new(2.5, -5.0)), rotate(Vec2::new(-2.5, 0.0))],
        egui::Stroke::new(2.0, palette.text_muted),
    );
    painter.line_segment(
        [rotate(Vec2::new(-2.5, 0.0)), rotate(Vec2::new(2.5, 5.0))],
        egui::Stroke::new(2.0, palette.text_muted),
    );
    if response
        .on_hover_text(if *collapsed_target {
            "Expand sidebar"
        } else {
            "Collapse sidebar"
        })
        .clicked()
    {
        *collapsed_target = !*collapsed_target;
    }
}

fn draw_sidebar_create_button(
    ui: &mut egui::Ui,
    slot: egui::Rect,
    collapse_progress: f32,
    collapsed: bool,
    create_dialog: &mut bool,
) {
    let palette = theme::palette();
    let button_size = Vec2::new(
        egui::lerp(slot.width()..=slot.height().min(52.0), collapse_progress),
        slot.height(),
    );
    let rect = egui::Rect::from_center_size(slot.center(), button_size);
    let response = ui.interact(
        rect,
        ui.make_persistent_id("sidebar-create"),
        egui::Sense::click(),
    );
    let painter = ui.painter();
    let corner_radius = egui::lerp(12.0..=16.0, collapse_progress);
    painter.rect_filled(rect, corner_radius, palette.accent);
    if response.hovered() {
        painter.rect_filled(rect, corner_radius, palette.accent_dark);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            corner_radius,
            egui::Stroke::new(1.5, palette.text),
            egui::StrokeKind::Inside,
        );
    }
    let icon_color = palette.accent_text;
    let center = egui::Pos2::new(
        egui::lerp(rect.left() + 24.0..=rect.center().x, collapse_progress),
        rect.center().y,
    );
    painter.line_segment(
        [
            egui::Pos2::new(center.x - 7.0, center.y),
            egui::Pos2::new(center.x + 7.0, center.y),
        ],
        egui::Stroke::new(2.5, icon_color),
    );
    painter.line_segment(
        [
            egui::Pos2::new(center.x, center.y - 7.0),
            egui::Pos2::new(center.x, center.y + 7.0),
        ],
        egui::Stroke::new(2.5, icon_color),
    );
    if !collapsed && collapse_progress < 0.25 {
        painter.text(
            egui::Pos2::new(rect.left() + 48.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "Create New",
            theme::font_bold(16.0),
            icon_color,
        );
        let shortcut_rect = egui::Rect::from_center_size(
            egui::Pos2::new(rect.right() - 21.0, rect.center().y),
            Vec2::new(18.0, 18.0),
        );
        painter.rect_filled(shortcut_rect, 5.0, palette.accent_soft);
        painter.text(
            shortcut_rect.center(),
            egui::Align2::CENTER_CENTER,
            "N",
            theme::font_mono(10.0),
            icon_color,
        );
    }
    if response.on_hover_text("Create New Project (N)").clicked() {
        *create_dialog = true;
    }
}

fn draw_sidebar_nav_item(
    ui: &mut egui::Ui,
    page: &ProjectPage,
    target_page: ProjectPage,
    label: &str,
    icon: MobileNavIcon,
    collapsed: bool,
    collapse_progress: f32,
    label_alpha: f32,
) -> bool {
    let palette = theme::palette();
    let row_height = egui::lerp(42.0..=52.0, collapse_progress);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), row_height),
        egui::Sense::click(),
    );
    let active = *page == target_page;
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, 11.0, palette.nav_active_bg);
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::Pos2::new(rect.left(), rect.top() + 9.0),
                egui::Pos2::new(rect.left() + 3.0, rect.bottom() - 9.0),
            ),
            2.0,
            palette.accent_dark,
        );
    } else if response.hovered() || response.is_pointer_button_down_on() {
        painter.rect_filled(rect, 11.0, palette.surface);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            11.0,
            egui::Stroke::new(1.5, palette.accent),
            egui::StrokeKind::Inside,
        );
    }

    let icon_center_x = egui::lerp(rect.left() + 25.0..=rect.center().x, collapse_progress);
    let icon_rect = egui::Rect::from_center_size(
        egui::Pos2::new(icon_center_x, rect.center().y),
        Vec2::splat(20.0),
    );
    draw_mobile_nav_icon(
        painter,
        icon,
        icon_rect,
        if active {
            palette.text
        } else {
            palette.text_muted
        },
    );
    if !collapsed {
        if target_page == ProjectPage::Projects {
            let badge = egui::Rect::from_center_size(
                egui::Pos2::new(rect.right() - 30.0, rect.center().y),
                Vec2::new(36.0, 18.0),
            );
            painter.rect_filled(badge, 6.0, palette.badge_new_bg);
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                "NEW",
                theme::font_extrabold(9.5),
                palette.badge_new_fg,
            );
        }
        painter.text(
            egui::Pos2::new(rect.left() + 50.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            if active {
                theme::font_semibold(14.0)
            } else {
                theme::font_medium(14.0)
            },
            sidebar_text_color(
                if active {
                    palette.text
                } else {
                    palette.text_muted
                },
                label_alpha,
            ),
        );
    }

    if collapsed {
        response.on_hover_text(label).clicked()
    } else {
        response.clicked()
    }
}

fn draw_sidebar_settings_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    collapsed: bool,
    collapse_progress: f32,
    label_alpha: f32,
) -> bool {
    let palette = theme::palette();
    let response = ui.interact(
        rect,
        ui.make_persistent_id("sidebar-settings"),
        egui::Sense::click(),
    );
    let painter = ui.painter();
    if response.hovered() || response.is_pointer_button_down_on() {
        painter.rect_filled(rect, 12.0, palette.surface_hover);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            12.0,
            egui::Stroke::new(1.5, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    let icon_center = egui::Pos2::new(
        egui::lerp(rect.left() + 25.0..=rect.center().x, collapse_progress),
        rect.center().y,
    );
    widgets::paint_icon(
        painter,
        widgets::Icon::Settings,
        egui::Rect::from_center_size(icon_center, Vec2::splat(21.0)),
        palette.text_muted,
    );
    if !collapsed {
        painter.text(
            egui::Pos2::new(rect.left() + 50.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "Settings",
            theme::font_medium(14.0),
            sidebar_text_color(palette.text_muted, label_alpha),
        );
    }
    if collapsed {
        response.on_hover_text("Settings").clicked()
    } else {
        response.clicked()
    }
}

fn draw_sidebar_profile(
    ui: &mut egui::Ui,
    slot: egui::Rect,
    collapsed: bool,
    collapse_progress: f32,
    label_alpha: f32,
    project_count: usize,
) {
    let palette = theme::palette();
    let target_size = slot.height().min(44.0);
    let rect_width = egui::lerp(slot.width()..=target_size, collapse_progress);
    let rect = egui::Rect::from_center_size(slot.center(), Vec2::new(rect_width, slot.height()));
    let response = ui.interact(
        rect,
        ui.make_persistent_id("sidebar-profile"),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    if !collapsed {
        painter.rect_filled(
            rect,
            egui::lerp(16.0..=rect.width() * 0.5, collapse_progress),
            palette.surface,
        );
    } else if response.hovered() {
        painter.circle_filled(rect.center(), rect.width() * 0.5, palette.surface_hover);
    }
    let avatar_center = egui::Pos2::new(
        egui::lerp(rect.left() + 22.0..=rect.center().x, collapse_progress),
        rect.center().y,
    );
    let avatar_radius = egui::lerp(17.0..=20.0, collapse_progress);
    painter.circle_filled(avatar_center, avatar_radius, palette.avatar_bg);
    painter.circle_stroke(
        avatar_center + Vec2::new(0.0, -4.5),
        4.0,
        egui::Stroke::new(1.8, palette.text_on_art),
    );
    painter.add(egui::Shape::line(
        vec![
            avatar_center + Vec2::new(-8.0, 9.0),
            avatar_center + Vec2::new(-6.0, 3.0),
            avatar_center + Vec2::new(0.0, 0.0),
            avatar_center + Vec2::new(6.0, 3.0),
            avatar_center + Vec2::new(8.0, 9.0),
        ],
        egui::Stroke::new(1.8, palette.text_on_art),
    ));
    if !collapsed && label_alpha > 0.0 {
        let text_x = rect.left() + 48.0;
        painter.text(
            egui::Pos2::new(text_x, rect.center().y - 7.0),
            egui::Align2::LEFT_CENTER,
            "Local Workspace",
            theme::font_bold(13.5),
            sidebar_text_color(palette.text, label_alpha),
        );
        painter.text(
            egui::Pos2::new(text_x, rect.center().y + 9.0),
            egui::Align2::LEFT_CENTER,
            format!(
                "{project_count} project{} saved",
                if project_count == 1 { "" } else { "s" }
            ),
            theme::font_regular(11.5),
            sidebar_text_color(palette.text_muted, label_alpha),
        );
    }
    if collapsed {
        response.on_hover_text("Local Workspace");
    }
}

#[derive(Clone, Copy)]
enum MobileNavIcon {
    Home,
    Tutorials,
    Projects,
    Templates,
}

fn draw_mobile_nav_icon(
    painter: &egui::Painter,
    kind: MobileNavIcon,
    rect: egui::Rect,
    color: Color32,
) {
    let stroke = egui::Stroke::new(1.7, color);
    match kind {
        MobileNavIcon::Home => {
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 3.0, rect.center().y - 1.0),
                    egui::Pos2::new(rect.center().x, rect.top() + 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x, rect.top() + 2.0),
                    egui::Pos2::new(rect.right() - 3.0, rect.center().y - 1.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 4.0, rect.center().y - 1.0),
                    egui::Pos2::new(rect.left() + 4.0, rect.bottom() - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 4.0, rect.bottom() - 3.0),
                    egui::Pos2::new(rect.right() - 4.0, rect.bottom() - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 4.0, rect.bottom() - 3.0),
                    egui::Pos2::new(rect.right() - 4.0, rect.center().y - 1.0),
                ],
                stroke,
            );
        }
        MobileNavIcon::Tutorials => {
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 8.0),
                    egui::Pos2::new(rect.center().x, rect.top() + 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x, rect.top() + 3.0),
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 8.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 8.0),
                    egui::Pos2::new(rect.center().x, rect.top() + 12.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x, rect.top() + 12.0),
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 8.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 5.0, rect.top() + 11.0),
                    egui::Pos2::new(rect.left() + 5.0, rect.bottom() - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 5.0, rect.top() + 11.0),
                    egui::Pos2::new(rect.right() - 5.0, rect.bottom() - 3.0),
                ],
                stroke,
            );
        }
        MobileNavIcon::Projects => {
            let project_rect = egui::Rect::from_min_max(
                egui::Pos2::new(rect.left() + 3.0, rect.top() + 4.0),
                egui::Pos2::new(rect.right() - 3.0, rect.bottom() - 3.0),
            );
            painter.rect_stroke(project_rect, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 8.0),
                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 1.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x - 3.0, rect.center().y - 3.0),
                    egui::Pos2::new(rect.center().x + 3.0, rect.center().y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x + 3.0, rect.center().y),
                    egui::Pos2::new(rect.center().x - 3.0, rect.center().y + 3.0),
                ],
                stroke,
            );
        }
        MobileNavIcon::Templates => {
            let template_rect = egui::Rect::from_min_max(
                egui::Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                egui::Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
            );
            painter.rect_stroke(template_rect, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 7.0),
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 7.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 7.0, rect.top() + 7.0),
                    egui::Pos2::new(rect.left() + 7.0, rect.bottom() - 2.0),
                ],
                stroke,
            );
        }
    }
}

fn draw_mobile_search_icon(painter: &egui::Painter, rect: egui::Rect) {
    let stroke = egui::Stroke::new(1.8, theme::palette().text_dim);
    painter.circle_stroke(
        egui::Pos2::new(rect.center().x - 1.5, rect.center().y - 1.5),
        5.5,
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.center().x + 2.5, rect.center().y + 2.5),
            egui::Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0),
        ],
        stroke,
    );
}

fn draw_upload_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let stroke = egui::Stroke::new(1.8, color);
    painter.line_segment(
        [
            egui::Pos2::new(rect.center().x, rect.top() + 2.0),
            egui::Pos2::new(rect.center().x, rect.center().y + 3.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.center().x - 4.0, rect.top() + 6.0),
            egui::Pos2::new(rect.center().x, rect.top() + 2.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.center().x, rect.top() + 2.0),
            egui::Pos2::new(rect.center().x + 4.0, rect.top() + 6.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.left() + 2.0, rect.center().y),
            egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
            egui::Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
            egui::Pos2::new(rect.right() - 2.0, rect.center().y),
        ],
        stroke,
    );
}

fn draw_header_search(ui: &mut egui::Ui, search_text: &mut String, width: f32) {
    let palette = theme::palette();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 40.0), egui::Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 11.0, palette.input_bg);
    painter.rect_stroke(
        rect,
        11.0,
        egui::Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    draw_mobile_search_icon(
        &painter,
        egui::Rect::from_center_size(
            egui::Pos2::new(rect.left() + 18.0, rect.center().y),
            Vec2::splat(16.0),
        ),
    );

    let trailing_width = if search_text.is_empty() { 30.0 } else { 34.0 };
    let input_rect = egui::Rect::from_min_max(
        egui::Pos2::new(rect.left() + 36.0, rect.top()),
        egui::Pos2::new(rect.right() - trailing_width, rect.bottom()),
    );
    let search = egui::TextEdit::singleline(search_text)
        .hint_text(
            RichText::new("Search projects, templates, or tutorials...").color(palette.text_dim),
        )
        .font(theme::font_regular(13.5))
        .text_color(palette.text)
        .desired_width(input_rect.width())
        .margin(Vec2::ZERO)
        .align(egui::Align2::LEFT_CENTER)
        .frame(egui::Frame::NONE);
    let response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(input_rect), |ui| {
            ui.add_sized(input_rect.size(), search)
        })
        .inner;

    if search_text.is_empty() {
        painter.text(
            egui::Pos2::new(rect.right() - 15.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            "/",
            theme::font_mono(11.0),
            palette.text_dim,
        );
    } else {
        let clear_rect = egui::Rect::from_center_size(
            egui::Pos2::new(rect.right() - 17.0, rect.center().y),
            Vec2::splat(28.0),
        );
        let clear = ui.interact(
            clear_rect,
            ui.make_persistent_id("header-search-clear"),
            egui::Sense::click(),
        );
        if clear.hovered() {
            painter.circle_filled(clear_rect.center(), 13.0, palette.surface_hover);
        }
        let center = clear_rect.center();
        for (start, end) in [
            (Vec2::new(-3.5, -3.5), Vec2::new(3.5, 3.5)),
            (Vec2::new(3.5, -3.5), Vec2::new(-3.5, 3.5)),
        ] {
            painter.line_segment(
                [center + start, center + end],
                egui::Stroke::new(1.5, palette.text_muted),
            );
        }
        if clear.clicked() {
            search_text.clear();
        }
    }

    if response.has_focus() {
        painter.rect_stroke(
            rect,
            11.0,
            egui::Stroke::new(1.5, palette.accent_dark),
            egui::StrokeKind::Inside,
        );
    }
}

const UPLOAD_LABEL: &str = "Upload ZIP";

fn draw_header_upload_button(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::palette();
    let font = theme::font_semibold(13.0);
    let button_width = header_upload_button_width(ui);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(button_width, 38.0), egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        10.0,
        if response.hovered() {
            palette.upload_hover
        } else {
            palette.upload_bg
        },
    );
    draw_upload_icon(
        painter,
        egui::Rect::from_min_size(
            egui::Pos2::new(rect.left() + 14.0, rect.top() + 11.0),
            Vec2::splat(16.0),
        ),
        palette.upload_fg,
    );
    painter.text(
        egui::Pos2::new(rect.left() + 37.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        UPLOAD_LABEL,
        font,
        palette.upload_fg,
    );
    response.on_hover_text("Upload an ExoAlight project ZIP")
}

fn draw_header_menu_button(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), egui::Sense::click());
    let painter = ui.painter();
    painter.circle_filled(
        rect.center(),
        19.0,
        if response.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        },
    );
    for y in [-6.0, 0.0, 6.0] {
        painter.line_segment(
            [
                egui::Pos2::new(rect.center().x - 7.0, rect.center().y + y),
                egui::Pos2::new(rect.center().x + 7.0, rect.center().y + y),
            ],
            egui::Stroke::new(
                1.8,
                if response.hovered() {
                    palette.text
                } else {
                    palette.text_muted
                },
            ),
        );
    }
    response.on_hover_text("Settings")
}

fn draw_header(
    ui: &mut egui::Ui,
    remote: &remote::Client,
    connections: &mut connect::Panel,
    search_text: &mut String,
    settings_open: &mut bool,
) -> Option<HeaderAction> {
    let mut action = None;
    let palette = theme::palette();
    let header_area = ui.available_rect_before_wrap();
    {
        let viewport_width = ui.ctx().input(|input| input.content_rect().width());
        let available_width = ui.available_width();
        let (_, _, _, controls_width) = content_layout_widths(available_width, viewport_width);
        let upload_width = header_upload_button_width(ui);
        let search_width = (controls_width - upload_width - 38.0 - 10.0)
            .min(460.0)
            .max(180.0);
        let (mut search_rect, upload_rect, menu_rect) =
            desktop_header_control_rects(header_area, viewport_width, search_width, upload_width);
        let mcp = egui::Rect::from_center_size(
            upload_rect.left_center() - egui::vec2(33., 0.),
            egui::vec2(50., 34.),
        );
        connections.trigger(ui, mcp);
        search_rect.max.x = search_rect.right().min(mcp.left() - 8.);
        if remote.active() {
            let right = mcp.left() - 8.;
            search_rect.max.x = search_rect
                .right()
                .min((right - 204.).max(search_rect.left() + 115.));
            let area = egui::Rect::from_min_max(
                search_rect.right_top() + Vec2::X * 8.,
                egui::pos2(right, search_rect.bottom()),
            );
            remote.badge(ui, area, false);
        }
        let search_width = search_rect.width();
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(search_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| draw_header_search(ui, search_text, search_width),
        );
        if ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(upload_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                draw_header_upload_button,
            )
            .inner
            .clicked()
        {
            action = Some(HeaderAction::OpenProject);
        }
        if ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(menu_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                draw_header_menu_button,
            )
            .inner
            .clicked()
        {
            action = Some(HeaderAction::Settings);
        }
    }
    ui.painter_at(header_area).line_segment(
        [header_area.left_bottom(), header_area.right_bottom()],
        egui::Stroke::new(1.0, palette.border),
    );
    if action == Some(HeaderAction::Settings) {
        *settings_open = true;
    }
    action
}

fn header_upload_button_width(ui: &egui::Ui) -> f32 {
    let label_width = ui.ctx().fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                UPLOAD_LABEL.to_owned(),
                theme::font_semibold(13.0),
                theme::palette().upload_fg,
            )
            .size()
            .x
    });
    14.0 + 16.0 + 7.0 + label_width + 14.0
}

fn draw_section_header(ui: &mut egui::Ui, title: &str, show_view_all: bool) -> bool {
    let palette = theme::palette();
    let mut view_all = false;
    let width = ui.available_width();
    let mobile = is_home_mobile_layout(ui.ctx().input(|input| input.content_rect().width()));
    let title_font = theme::font_extrabold(if mobile { 18.0 } else { 20.0 });
    let title_width = ui
        .painter()
        .layout_no_wrap(title.to_owned(), title_font.clone(), palette.text)
        .size()
        .x;
    let stacked = show_view_all && title_width + 80. > width;
    if stacked {
        ui.label(
            RichText::new(title)
                .font(title_font.clone())
                .color(palette.text),
        );
    }
    ui.allocate_ui_with_layout(
        Vec2::new(width, 32.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            if !stacked {
                ui.label(RichText::new(title).font(title_font).color(palette.text));
            }
            if show_view_all {
                let font = theme::font_medium(13.5);
                let color = palette.text_muted;
                let button_width = ui.ctx().fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap("View all ›".to_owned(), font.clone(), color)
                        .size()
                        .x
                });
                let right = ui.max_rect().right();
                let button_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(right - button_width, ui.max_rect().top()),
                    Vec2::new(button_width, 32.0),
                );
                let response = ui.interact(
                    button_rect,
                    ui.make_persistent_id(("section-view-all", title)),
                    egui::Sense::click(),
                );
                ui.painter().text(
                    egui::Pos2::new(button_rect.right(), button_rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "View all ›",
                    font,
                    if response.hovered() {
                        palette.text
                    } else {
                        color
                    },
                );
                view_all = response.clicked();
            }
        },
    );
    ui.add_space(if mobile { 11.0 } else { 14.0 });
    view_all
}

fn draw_template_gradient_circle(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    start: Color32,
    end: Color32,
) {
    let mut mesh = egui::Mesh::default();
    let segments = 32;
    let gradient_color = |pos: egui::Pos2| {
        let t = ((pos.x - center.x + radius + pos.y - center.y + radius) / (radius * 4.0))
            .clamp(0.0, 1.0);
        Color32::from_rgb(
            (start.r() as f32 + (end.r() as f32 - start.r() as f32) * t).round() as u8,
            (start.g() as f32 + (end.g() as f32 - start.g() as f32) * t).round() as u8,
            (start.b() as f32 + (end.b() as f32 - start.b() as f32) * t).round() as u8,
        )
    };
    mesh.colored_vertex(center, gradient_color(center));
    for index in 0..=segments {
        let angle = std::f32::consts::TAU * index as f32 / segments as f32;
        let pos = center + Vec2::new(angle.cos() * radius, angle.sin() * radius);
        mesh.colored_vertex(pos, gradient_color(pos));
    }
    for index in 0..segments {
        mesh.add_triangle(0, index + 1, index + 2);
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn template_circle(
    ui: &mut egui::Ui,
    label: &str,
    symbol: &str,
    start: Color32,
    end: Color32,
    mobile: bool,
) -> egui::Response {
    let palette = theme::palette();
    let ring_diameter = if mobile { 72.0 } else { 92.0 };
    let item_width = if mobile {
        TEMPLATE_CIRCLE_ITEM_WIDTH
    } else {
        112.0
    };
    let item_height = if mobile {
        TEMPLATE_CIRCLE_ITEM_HEIGHT
    } else {
        140.0
    };
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(item_width, item_height), egui::Sense::click());
    let painter = ui.painter_at(rect);
    let outer_radius = ring_diameter * 0.5;
    let circle_center = egui::Pos2::new(rect.center().x, rect.top() + outer_radius + 4.0);
    let circle_bounds = egui::Rect::from_center_size(circle_center, Vec2::splat(ring_diameter));
    let clip_rect = ui.clip_rect();
    if circle_bounds.left() < clip_rect.left() || circle_bounds.right() > clip_rect.right() {
        return response;
    }
    painter.circle_filled(circle_center, outer_radius - 1.25, palette.canvas);
    painter.circle_stroke(
        circle_center,
        outer_radius,
        egui::Stroke::new(2.5, palette.accent),
    );
    draw_template_gradient_circle(&painter, circle_center, outer_radius - 6.0, start, end);
    let icon_size = outer_radius * 0.82;
    let ink = if start.r() as u16 + start.g() as u16 + start.b() as u16 > 630 {
        Color32::from_rgb(177, 89, 16)
    } else {
        Color32::WHITE
    };
    let mut points = viewport::shape_local_points(Vec2::splat(icon_size), symbol);
    for point in &mut points {
        *point += circle_center.to_vec2();
    }
    crate::shapes::paint(&painter, &points, ink);
    if symbol == "Sparkle" {
        for (dx, dy) in [(-0.45, -0.32), (0.42, 0.31)] {
            painter.circle_filled(
                circle_center + Vec2::new(dx, dy) * icon_size,
                icon_size * 0.074,
                ink,
            );
        }
    }
    let label_pos = egui::Pos2::new(rect.center().x, rect.top() + ring_diameter + 13.0);
    let label_color = palette.text;
    painter.text(
        label_pos,
        egui::Align2::CENTER_TOP,
        label,
        theme::font_medium(12.5),
        label_color,
    );
    response
}

fn draw_template_circles(ui: &mut egui::Ui, mobile: bool, search_text: &str) -> Option<usize> {
    let gradients = theme::palette().template_circle_gradients;
    let icons = ["Quad", "Multifoil", "Triangle", "Sparkle", "Sun", "Circle"];
    let templates = std::array::from_fn::<_, 6, _>(|i| {
        (TEMPLATES[i].0, icons[i], gradients[i][0], gradients[i][1])
    });
    let query = search_text.trim().to_ascii_lowercase();
    let mut clicked = None;
    let visible_count = templates
        .iter()
        .filter(|(label, _, _, _)| query.is_empty() || label.to_ascii_lowercase().contains(&query))
        .count();
    let item_gap = if mobile {
        let viewport_width = ui.available_rect_before_wrap().width();
        mobile_template_layout(viewport_width).1
    } else {
        16.0
    };
    let mut draw = |ui: &mut egui::Ui| {
        let mut drawn = 0;
        for (i, (label, symbol, start, end)) in templates.into_iter().enumerate() {
            if query.is_empty() || label.to_ascii_lowercase().contains(&query) {
                if template_circle(ui, label, symbol, start, end, mobile).clicked() {
                    clicked = Some(i);
                }
                drawn += 1;
                if drawn < visible_count {
                    ui.add_space(item_gap);
                }
            }
        }
    };
    if mobile {
        ui.add_space(4.0);
        egui::ScrollArea::horizontal()
            .id_salt("home-template-carousel")
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(MOBILE_TEMPLATE_RAIL_PADDING);
                    draw(ui);
                    ui.add_space(20.0);
                });
            });
        ui.add_space(8.0);
    } else {
        ui.horizontal_wrapped(|ui| draw(ui));
    }
    clicked
}

pub(crate) fn project_fps(project: &serde_json::Value) -> u64 {
    let numerator = project["frame_rate"]["numerator"].as_u64().unwrap_or(0);
    let denominator = project["frame_rate"]["denominator"]
        .as_u64()
        .unwrap_or(1)
        .max(1);
    numerator / denominator
}

fn project_ratio(project: &serde_json::Value) -> &'static str {
    let width = project["width"].as_u64().unwrap_or(1920);
    let height = project["height"].as_u64().unwrap_or(1080);
    if width * 9 == height * 16 {
        "16:9"
    } else if width * 16 == height * 9 {
        "9:16"
    } else if width == height {
        "1:1"
    } else if width * 5 == height * 4 {
        "4:5"
    } else if width * 3 == height * 4 {
        "4:3"
    } else {
        "Custom"
    }
}

fn project_resolution(project: &serde_json::Value) -> &'static str {
    let height = project["height"].as_u64().unwrap_or(1080);
    match height {
        2160 => "4K",
        720 => "720p",
        _ => "1080p",
    }
}

fn draw_dashed_rect(painter: &egui::Painter, rect: egui::Rect, stroke: egui::Stroke) {
    let rect = rect.shrink(0.75);
    let radius = rect.width().min(rect.height()).min(16.0);
    let corners = [
        (
            egui::Pos2::new(rect.right() - radius, rect.top() + radius),
            -std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::Pos2::new(rect.right() - radius, rect.bottom() - radius),
            0.0,
        ),
        (
            egui::Pos2::new(rect.left() + radius, rect.bottom() - radius),
            std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::Pos2::new(rect.left() + radius, rect.top() + radius),
            std::f32::consts::PI,
        ),
    ];
    let mut points = vec![egui::Pos2::new(rect.left() + radius, rect.top())];
    for (center, start_angle) in corners {
        points.push(center + Vec2::new(start_angle.cos() * radius, start_angle.sin() * radius));
        for step in 1..=8 {
            let angle = start_angle + std::f32::consts::FRAC_PI_2 * step as f32 / 8.0;
            points.push(center + Vec2::new(angle.cos() * radius, angle.sin() * radius));
        }
    }

    let mut drawing_dash = true;
    let mut remaining: f32 = 6.0;
    for index in 0..points.len() {
        let from = points[index];
        let to = points[(index + 1) % points.len()];
        let delta = to - from;
        let length = delta.length();
        if length <= 0.0 {
            continue;
        }
        let mut offset = 0.0;
        while offset < length {
            let segment_length = remaining.min(length - offset);
            if drawing_dash {
                painter.line_segment(
                    [
                        from + delta * (offset / length),
                        from + delta * ((offset + segment_length) / length),
                    ],
                    stroke,
                );
            }
            offset += segment_length;
            remaining -= segment_length;
            if remaining <= f32::EPSILON {
                drawing_dash = !drawing_dash;
                remaining = if drawing_dash { 6.0 } else { 4.0 };
            }
        }
    }
}

#[derive(Clone, Copy)]
enum ProjectMetaIcon {
    Aspect,
    Resolution,
    Folder,
    Fps,
}

fn draw_project_meta_icon(
    painter: &egui::Painter,
    kind: ProjectMetaIcon,
    rect: egui::Rect,
    color: Color32,
) {
    let stroke = egui::Stroke::new(1.35, color);
    match kind {
        ProjectMetaIcon::Aspect => {
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 6.0),
                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
                    egui::Pos2::new(rect.left() + 6.0, rect.bottom() - 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 6.0),
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 2.0),
                    egui::Pos2::new(rect.right() - 6.0, rect.top() + 2.0),
                ],
                stroke,
            );
        }
        ProjectMetaIcon::Resolution => {
            painter.rect_stroke(
                egui::Rect::from_min_max(
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                    egui::Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
                ),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        ProjectMetaIcon::Folder => {
            painter.rect_stroke(
                egui::Rect::from_min_max(
                    egui::Pos2::new(rect.left() + 1.0, rect.top() + 4.0),
                    egui::Pos2::new(rect.right() - 1.0, rect.bottom() - 2.0),
                ),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 4.0),
                    egui::Pos2::new(rect.left() + 5.0, rect.top() + 1.0),
                ],
                stroke,
            );
        }
        ProjectMetaIcon::Fps => {
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x, rect.top() + 1.0),
                    egui::Pos2::new(rect.right() - 1.0, rect.center().y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 1.0, rect.center().y),
                    egui::Pos2::new(rect.center().x, rect.bottom() - 1.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x, rect.bottom() - 1.0),
                    egui::Pos2::new(rect.left() + 1.0, rect.center().y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 1.0, rect.center().y),
                    egui::Pos2::new(rect.center().x, rect.top() + 1.0),
                ],
                stroke,
            );
        }
    }
}

fn create_project_card(ui: &mut egui::Ui, mobile: bool) -> egui::Response {
    let palette = theme::palette();
    let height = if mobile { 78.0 } else { 112.0 };
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::click(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        16.0,
        if response.hovered() {
            palette.card_hover
        } else {
            palette.card
        },
    );
    draw_dashed_rect(
        &painter,
        rect,
        egui::Stroke::new(
            2.0,
            if response.hovered() {
                palette.accent_dark
            } else {
                palette.border_dashed
            },
        ),
    );
    let label_size = if mobile { 15.0 } else { 16.5 };
    let label_font = theme::font_semibold(label_size);
    let label_color = palette.text;
    let label_width = ui.ctx().fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                "Create New Project".to_owned(),
                label_font.clone(),
                label_color,
            )
            .size()
            .x
    });
    let group_width = 38.0 + 12.0 + label_width;
    let group_left = rect.center().x - group_width * 0.5;
    let circle_rect = egui::Rect::from_center_size(
        egui::Pos2::new(group_left + 19.0, rect.center().y),
        Vec2::splat(38.0),
    );
    painter.circle_filled(circle_rect.center(), 19.0, palette.accent);
    for d in [Vec2::X, Vec2::Y] {
        painter.line_segment(
            [circle_rect.center() - d * 7., circle_rect.center() + d * 7.],
            egui::Stroke::new(1.7, palette.accent_text),
        );
    }
    let label_pos = egui::Pos2::new(group_left + 50.0, rect.center().y);
    painter.text(
        label_pos,
        egui::Align2::LEFT_CENTER,
        "Create New Project",
        label_font,
        label_color,
    );
    response
}

fn truncate_project_title(
    ui: &egui::Ui,
    title: &str,
    max_width: f32,
    font: egui::FontId,
    color: Color32,
) -> String {
    ui.ctx().fonts_mut(|fonts| {
        let mut characters: Vec<char> = title.chars().collect();
        loop {
            let mut candidate: String = characters.iter().collect();
            if candidate != title {
                candidate.push('…');
            }
            if fonts
                .layout_no_wrap(candidate.clone(), font.clone(), color)
                .size()
                .x
                <= max_width
            {
                return candidate;
            }
            if characters.pop().is_none() {
                return "…".to_owned();
            }
        }
    })
}

fn project_card(
    ui: &mut egui::Ui,
    project: &serde_json::Value,
    mobile: bool,
    selecting: bool,
    selected: bool,
    trash: bool,
) -> Option<ProjectCardAction> {
    let palette = theme::palette();
    let height = if mobile { 88.0 } else { 112.0 };
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::click(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, if response.hovered() { 1.0 } else { 2.0 }))
            .expand(if response.hovered() { 4.0 } else { 2.0 }),
        16.0,
        palette.shadow_color,
    );
    painter.rect_filled(
        rect,
        16.0,
        if response.hovered() {
            palette.card_hover
        } else {
            palette.card
        },
    );
    painter.rect_stroke(
        rect,
        16.0,
        egui::Stroke::new(
            1.0,
            if response.hovered() {
                palette.accent_dark
            } else {
                palette.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    let padding = if mobile { 10.0 } else { 12.0 };
    let thumb_width = if mobile { 72.0 } else { 92.0 };
    let thumb_height = if mobile { 72.0 } else { 84.0 };
    let thumb = egui::Rect::from_min_size(
        egui::Pos2::new(rect.left() + padding, rect.center().y - thumb_height * 0.5),
        Vec2::new(thumb_width, thumb_height),
    );
    library::thumbnail(&painter, thumb, project);
    if selected {
        painter.rect_stroke(
            rect,
            14.,
            egui::Stroke::new(2., palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    let badge_rect = egui::Rect::from_center_size(
        egui::Pos2::new(thumb.center().x, thumb.bottom() - 10.0),
        Vec2::new(60.0, 16.0),
    );
    painter.rect_filled(badge_rect, 6.0, palette.thumbnail_overlay);
    painter.text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        {
            let secs =
                project["duration_frames"].as_u64().unwrap_or(0) / project_fps(project).max(1);
            format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
        },
        theme::font_mono_semibold(10.0),
        palette.text_on_art,
    );
    let title = project["title"].as_str().unwrap_or("Untitled Project");
    let id = project["id"].as_str().unwrap_or_default().to_owned();
    let text_left = thumb.right() + 14.0;
    let title_pos = egui::Pos2::new(text_left, rect.top() + 23.0);
    let title_color = palette.text;
    let title_font = theme::font_bold(if mobile { 14.5 } else { 15.5 });
    let title_right = rect.right() - if mobile { 42.0 } else { 48.0 };
    let title_display = truncate_project_title(
        ui,
        title,
        (title_right - text_left).max(0.0),
        title_font.clone(),
        title_color,
    );
    painter.text(
        title_pos,
        egui::Align2::LEFT_CENTER,
        title_display,
        title_font,
        title_color,
    );
    let meta_color = palette.text_muted;
    let meta_y = rect.top() + 55.0;
    let meta_col2 = text_left + ((rect.right() - text_left - 4.) * 0.5).min(82.0);
    let meta_row2 = meta_y + 18.0;
    let meta_icon_size = Vec2::splat(12.0);
    let meta_font = theme::font_regular(if rect.width() < 265. { 9.5 } else { 11. });

    let ratio_icon_rect =
        egui::Rect::from_center_size(egui::Pos2::new(text_left + 6.0, meta_y), meta_icon_size);
    draw_project_meta_icon(
        &painter,
        ProjectMetaIcon::Aspect,
        ratio_icon_rect,
        meta_color,
    );
    painter.text(
        egui::Pos2::new(text_left + 16.0, meta_y),
        egui::Align2::LEFT_CENTER,
        project_ratio(project),
        meta_font.clone(),
        meta_color,
    );
    let resolution_icon_rect =
        egui::Rect::from_center_size(egui::Pos2::new(meta_col2 + 6.0, meta_y), meta_icon_size);
    draw_project_meta_icon(
        &painter,
        ProjectMetaIcon::Resolution,
        resolution_icon_rect,
        meta_color,
    );
    painter.text(
        egui::Pos2::new(meta_col2 + 16.0, meta_y),
        egui::Align2::LEFT_CENTER,
        project_resolution(project),
        meta_font.clone(),
        meta_color,
    );
    let folder_icon_rect =
        egui::Rect::from_center_size(egui::Pos2::new(text_left + 6.0, meta_row2), meta_icon_size);
    draw_project_meta_icon(
        &painter,
        ProjectMetaIcon::Folder,
        folder_icon_rect,
        palette.folder_icon,
    );
    painter.text(
        egui::Pos2::new(text_left + 16.0, meta_row2),
        egui::Align2::LEFT_CENTER,
        {
            let kb = project["bytes"].as_u64().unwrap_or(0).div_ceil(1024);
            if kb >= 1024 {
                format!("{:.1}MB", kb as f32 / 1024.)
            } else {
                format!("{kb}KB")
            }
        },
        meta_font.clone(),
        meta_color,
    );
    let fps_icon_rect =
        egui::Rect::from_center_size(egui::Pos2::new(meta_col2 + 6.0, meta_row2), meta_icon_size);
    draw_project_meta_icon(&painter, ProjectMetaIcon::Fps, fps_icon_rect, meta_color);
    painter.text(
        egui::Pos2::new(meta_col2 + 16.0, meta_row2),
        egui::Align2::LEFT_CENTER,
        format!("{}fps", project_fps(project)),
        meta_font,
        meta_color,
    );
    let more_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.right() - 24.0, rect.top() + 24.0),
        Vec2::splat(32.0),
    );
    if selecting || trash {
        let color = if selected {
            palette.accent
        } else {
            palette.text_muted
        };
        painter.circle_stroke(more_rect.center(), 10., egui::Stroke::new(1.5, color));
        if selected {
            painter.circle_filled(more_rect.center(), 6.5, color);
        }
        return response.clicked().then_some(ProjectCardAction::Toggle(id));
    }
    if response.secondary_clicked()
        || (response.clicked() && ui.input(|i| i.modifiers.command || i.modifiers.shift))
    {
        return Some(ProjectCardAction::Toggle(id));
    }
    let more_response = ui.interact(
        more_rect,
        ui.make_persistent_id(("project-more", &id)),
        egui::Sense::click(),
    );
    if more_response.hovered() {
        painter.circle_filled(more_rect.center(), 16.0, palette.surface);
    }
    for offset in [-5.0, 0.0, 5.0] {
        painter.circle_filled(
            more_rect.center() + Vec2::new(offset, 0.0),
            1.5,
            if more_response.hovered() {
                palette.text
            } else {
                meta_color
            },
        );
    }
    let mut action = None;
    egui::Popup::menu(&more_response).show(|ui| {
        if ui.button("Open in Editor").clicked() {
            action = Some(ProjectCardAction::Open(id.clone()));
        }
        if ui.button("Select").clicked() {
            action = Some(ProjectCardAction::Toggle(id.clone()));
        }
        if ui.button("Rename").clicked() {
            action = Some(ProjectCardAction::Rename(id.clone()));
        }
        if ui.button("Duplicate").clicked() {
            action = Some(ProjectCardAction::Duplicate(id.clone()));
        }
        if ui
            .add(
                egui::Button::new(RichText::new("Delete").color(palette.danger))
                    .fill(palette.danger_soft),
            )
            .clicked()
        {
            action = Some(ProjectCardAction::Delete(id.clone()));
        }
    });
    if response.clicked() {
        action = Some(ProjectCardAction::Open(id));
    }
    action
}

fn draw_project_grid(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    app: &mut MotionApp,
    include_create: bool,
    limit: Option<usize>,
) {
    let mobile = is_home_mobile_layout(ui.ctx().input(|input| input.content_rect().width()));
    let projects = app.filtered_projects();
    let project_count = projects.len().min(limit.unwrap_or(usize::MAX));
    let mut action = None;
    if projects.is_empty() && !include_create {
        ui.label(
            RichText::new("No projects yet. Create one or open an ExoAlight project file.")
                .color(theme::palette().text_muted),
        );
        return;
    }
    let (columns, gap, card_width) = project_grid_layout(ui.available_width(), mobile);
    let item_count = project_count + usize::from(include_create);
    let create_height = if mobile { 78.0 } else { 112.0 };
    let project_height = if mobile { 88.0 } else { 112.0 };
    for row_start in (0..item_count).step_by(columns) {
        let row_end = (row_start + columns).min(item_count);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for item_index in row_start..row_end {
                if item_index > row_start {
                    ui.add_space(gap);
                }
                if include_create && item_index == 0 {
                    ui.allocate_ui(Vec2::new(card_width, create_height), |ui| {
                        if create_project_card(ui, mobile).clicked() {
                            app.create_dialog = true;
                        }
                    });
                } else {
                    let project_index = item_index - usize::from(include_create);
                    if let Some(project) = projects.get(project_index) {
                        ui.allocate_ui(Vec2::new(card_width, project_height), |ui| {
                            if let Some(project_action) = project_card(
                                ui,
                                project,
                                mobile,
                                app.library.selecting,
                                app.library
                                    .selected
                                    .contains(project["id"].as_str().unwrap_or("")),
                                app.page == ProjectPage::Projects
                                    && app.library_section == LibrarySection::Trash,
                            ) {
                                action = Some(project_action);
                            }
                        });
                    }
                }
            }
        });
    }
    if let Some(action) = action {
        app.card_action(ctx, action);
    }
}

pub(crate) const TEMPLATES: [(&str, &str); 6] = [
    ("Card flip", "3D"),
    ("Ripple", "DISTORT"),
    ("Pyramid", "3D"),
    ("Particles", "MOTION"),
    ("Exposure", "COLOR"),
    ("Soft focus", "BLUR"),
];
pub(crate) const TUTORIALS: [(&str, &str); 3] = [
    (
        "Getting Started - Part One",
        "Learn the basics of layers and the timeline.",
    ),
    (
        "Getting Started - Part Two",
        "Move a shape with position keyframes.",
    ),
    ("Smooth Transitions", "Fine-tune speed with easing curves."),
];

fn draw_settings_close_button(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.circle_filled(rect.center(), 18.0, palette.surface);
    widgets::paint_icon(
        &painter,
        widgets::Icon::Close,
        rect.shrink(10.),
        palette.text_muted,
    );
    response
}

fn draw_settings_toggle(ui: &mut egui::Ui, value: &mut bool) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(46.0, 26.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        13.0,
        if *value {
            palette.accent
        } else {
            palette.surface_hover
        },
    );
    let knob_x = if *value {
        rect.right() - 13.0
    } else {
        rect.left() + 13.0
    };
    painter.circle_filled(
        egui::Pos2::new(knob_x, rect.center().y),
        10.0,
        palette.panel,
    );
    if response.clicked() {
        *value = !*value;
    }
    response
}

fn draw_settings_link_row(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        14.0,
        if response.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        },
    );
    painter.text(
        egui::Pos2::new(rect.left() + 16.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        palette.text,
    );
    painter.text(
        egui::Pos2::new(rect.right() - 16.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "›",
        egui::FontId::proportional(18.0),
        palette.text_muted,
    );
    response
}

fn draw_settings_appearance(ui: &mut egui::Ui, mode: &mut theme::ThemeMode) {
    let palette = theme::palette();
    ui.label(
        RichText::new("Appearance")
            .size(12.0)
            .strong()
            .color(palette.text_muted),
    );
    egui::Frame::new()
        .fill(palette.panel)
        .inner_margin(4.0)
        .corner_radius(14.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal(|ui| {
                let button_width = (ui.available_width() - 8.0) / 3.0;
                for (option, label) in [
                    (theme::ThemeMode::Light, "LIGHT"),
                    (theme::ThemeMode::Dark, "DARK"),
                    (theme::ThemeMode::System, "SYSTEM"),
                ] {
                    let active = *mode == option;
                    if ui
                        .add_sized(
                            [button_width, 32.0],
                            egui::Button::new(
                                RichText::new(label).size(12.0).strong().color(if active {
                                    palette.accent
                                } else {
                                    palette.text
                                }),
                            )
                            .fill(if active {
                                palette.segmented_active_bg
                            } else {
                                palette.panel
                            })
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(10.0),
                        )
                        .clicked()
                    {
                        *mode = option;
                    }
                }
            });
        });
}

fn draw_settings_drawer(
    ctx: &egui::Context,
    app: &mut MotionApp,
    just_opened: bool,
) -> Option<egui::Rect> {
    if !app.settings_open {
        return None;
    }
    if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
        app.settings_open = false;
        return None;
    }

    let content_rect = ctx.content_rect();
    let phone = is_home_mobile_layout(content_rect.width());
    let drawer_width = (content_rect.width() * if phone { 0.80 } else { 0.92 })
        .clamp(230., 356.)
        .min(content_rect.width());
    let drawer_size = Vec2::new(drawer_width, content_rect.height());
    let drawer_rect = egui::Rect::from_min_size(
        egui::Pos2::new(
            if phone {
                content_rect.left()
            } else {
                content_rect.right() - drawer_width
            },
            content_rect.top(),
        ),
        drawer_size,
    );
    let palette = theme::palette();
    let backdrop_response = egui::Area::new(egui::Id::unique("settings-drawer-backdrop"))
        .movable(false)
        .interactable(true)
        .sense(egui::Sense::click())
        .constrain(false)
        .order(egui::Order::Foreground)
        .fixed_pos(content_rect.min)
        .default_size(content_rect.size())
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(content_rect.size(), egui::Sense::hover());
            ui.painter_at(rect).rect_filled(rect, 0.0, palette.scrim);
        });
    let pointer_clicked_outside = ctx.input(|input| {
        input.pointer.primary_clicked()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|position| !drawer_rect.contains(position))
    });
    let backdrop_clicked = backdrop_response.response.clicked() || pointer_clicked_outside;
    if backdrop_clicked && !just_opened {
        app.settings_open = false;
        return None;
    }

    let drawer_response = egui::Area::new(egui::Id::unique("settings-drawer"))
        .movable(false)
        .interactable(true)
        .sense(egui::Sense::click())
        .constrain(false)
        .order(egui::Order::Foreground)
        .fixed_pos(drawer_rect.min)
        .default_size(drawer_size)
        .show(ctx, |ui| {
            ui.set_min_size(drawer_size);
            ui.set_max_size(drawer_size);
            ui.allocate_ui(drawer_size, |ui| {
                egui::Frame::new()
                    .fill(palette.panel)
                    .inner_margin(egui::Margin {
                        left: 18,
                        right: 18,
                        top: 20,
                        bottom: 28,
                    })
                    .shadow(egui::Shadow {
                        offset: [-8, 0],
                        blur: 28,
                        spread: 0,
                        color: palette.shadow_color,
                    })
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("settings-drawer-scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 14.0;
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Settings")
                                                .size(21.0)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if draw_settings_close_button(ui).clicked() {
                                                    app.settings_open = false;
                                                }
                                            },
                                        );
                                    });

                                    app.connections.update_card(ui);
                                    egui::Frame::new()
                                        .fill(palette.surface)
                                        .inner_margin(16.0)
                                        .corner_radius(18.0)
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 16.0;
                                            draw_settings_appearance(ui, &mut app.theme_mode);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(if drawer_width < 260. {
                                                        "Reduce motion"
                                                    } else {
                                                        "Reduce Home motion"
                                                    })
                                                    .size(13.)
                                                    .color(palette.text),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        draw_settings_toggle(
                                                            ui,
                                                            &mut app.feed.reduced,
                                                        );
                                                    },
                                                );
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(if drawer_width < 260. {
                                                        "Low quality"
                                                    } else {
                                                        "Low Quality Preview"
                                                    })
                                                    .size(14.0)
                                                    .strong()
                                                    .color(palette.text),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        draw_settings_toggle(
                                                            ui,
                                                            &mut app.low_quality_preview,
                                                        );
                                                    },
                                                );
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(if drawer_width < 300. {
                                                        "Layer duration"
                                                    } else {
                                                        "Default Layer Duration"
                                                    })
                                                    .size(14.0)
                                                    .strong()
                                                    .color(palette.text),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.spacing_mut().interact_size.y = 38.0;
                                                        ui.style_mut()
                                                            .visuals
                                                            .widgets
                                                            .inactive
                                                            .bg_fill = palette.panel;
                                                        ui.style_mut()
                                                            .visuals
                                                            .widgets
                                                            .inactive
                                                            .bg_stroke =
                                                            egui::Stroke::new(1.0, palette.border);
                                                        ui.style_mut()
                                                            .visuals
                                                            .widgets
                                                            .inactive
                                                            .corner_radius =
                                                            egui::CornerRadius::same(12);
                                                        let duration_width = if drawer_width < 300.0
                                                        {
                                                            55.0
                                                        } else {
                                                            96.0
                                                        };
                                                        egui::ComboBox::from_id_salt(
                                                            "default-layer-duration",
                                                        )
                                                        .selected_text(&app.default_duration)
                                                        .width(duration_width)
                                                        .show_ui(ui, |ui| {
                                                            for duration in ["1s", "2s", "3s", "5s"]
                                                            {
                                                                ui.selectable_value(
                                                                    &mut app.default_duration,
                                                                    duration.to_owned(),
                                                                    duration,
                                                                );
                                                            }
                                                        });
                                                    },
                                                );
                                            });
                                            ui.label(
                                                RichText::new("Audio Resampling")
                                                    .size(12.0)
                                                    .strong()
                                                    .color(palette.text_muted),
                                            );
                                            egui::Frame::new()
                                                .fill(palette.panel)
                                                .inner_margin(4.0)
                                                .corner_radius(14.0)
                                                .show(ui, |ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                    ui.horizontal(|ui| {
                                                        let button_width =
                                                            (ui.available_width() - 8.0) / 3.0;
                                                        for option in ["LOW", "HIGH", "ULTRA"] {
                                                            let active =
                                                                app.audio_resampling == option;
                                                            let response = ui.add_sized(
                                                                [button_width, 32.0],
                                                                egui::Button::new(
                                                                    RichText::new(option)
                                                                        .size(12.0)
                                                                        .strong()
                                                                        .color(if active {
                                                                            palette.accent
                                                                        } else {
                                                                            palette.text
                                                                        }),
                                                                )
                                                                .fill(if active {
                                                                    palette.segmented_active_bg
                                                                } else {
                                                                    palette.panel
                                                                })
                                                                .stroke(egui::Stroke::NONE)
                                                                .corner_radius(10.0),
                                                            );
                                                            if response.clicked() {
                                                                app.audio_resampling =
                                                                    option.to_owned();
                                                            }
                                                        }
                                                    });
                                                });
                                        });

                                    for label in [
                                        "About",
                                        "Privacy Settings",
                                        "Open Source Libraries",
                                        "Get Support",
                                    ] {
                                        if draw_settings_link_row(ui, label).clicked() {
                                            app.settings_open = false;
                                            app.feed.info = Some(label);
                                        }
                                    }
                                });
                            });
                    });
            });
        });
    Some(drawer_response.response.rect)
}

fn draw_content(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut MotionApp) {
    let page = app.page;
    let available_width = ui.available_width();
    let viewport_width = ctx.input(|input| input.content_rect().width());
    let (content_width, centering_padding, side_padding, inner_width) =
        content_layout_widths(available_width, viewport_width);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if centering_padding > 0.0 {
            ui.add_space(centering_padding);
        }
        ui.vertical(|ui| {
            ui.set_width(content_width);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(side_padding);
                ui.vertical(|ui| {
                    ui.set_width(inner_width);
                    let progress = app.feed.progress(ctx, page);
                    ui.set_opacity(0.5 + progress * 0.5);
                    ui.add_space((1. - progress) * 9.);
                    if page != ProjectPage::Projects && app.library.selecting {
                        app.library.cancel();
                    }
                    match page {
                        ProjectPage::Home => home::feed(ui, ctx, app),
                        ProjectPage::Projects => library::projects(ui, ctx, app),
                        ProjectPage::Templates => home::templates(ui, app),
                        ProjectPage::Tutorials => home::tutorials(ui, app),
                        ProjectPage::Editor => {}
                    }
                    if !app.status.is_empty() && app.page != ProjectPage::Editor {
                        ui.add_space(14.0);
                        ui.label(RichText::new(&app.status).color(theme::palette().accent));
                    }
                });
            });
        });
    });
}

fn responsive_editor_widths(editor_width: f32) -> EditorPanelWidths {
    EditorPanelWidths {
        left_rail: 48.0,
        right_rail: 56.0,
        inspector_min: 256.0,
        inspector_max: 310.0,
        inspector_default: (editor_width * 0.24).clamp(256.0, 310.0),
    }
}

fn selection_header(ui: &mut egui::Ui, state: &mut EditorState) -> bool {
    use state::{GroupMode::*, LayerAlignment::*};
    use widgets::{header_button as action, Icon};
    let p = theme::palette();
    if state.is_multi() {
        let w = ui.available_width();
        let size = (w / 10.0 - 3.0).clamp(16.0, 34.0);
        ui.spacing_mut().item_spacing.x = 3.0;
        if action(ui, Icon::Close, "Exit Multi-Select", size).clicked() {
            state.multi_select_mode = false;
            state.ms_align_open = false;
            state.select_layer(None);
            return true;
        }
        if state.ms_align_open {
            if action(ui, Icon::Next(false), "Back", size).clicked() {
                state.ms_align_open = false;
            }
            for (alignment, tip) in [
                (Left, "Align Left"),
                (CenterH, "Align Center H"),
                (Right, "Align Right"),
                (Top, "Align Top"),
                (CenterV, "Align Center V"),
                (Bottom, "Align Bottom"),
                (DistributeH, "Distribute H"),
                (DistributeV, "Distribute V"),
            ] {
                if action(ui, Icon::Align(alignment), tip, size).clicked() {
                    state.align_selected(alignment);
                }
            }
        } else {
            let n = state.selected_ids.len();
            let label = if w < 295. {
                n.to_string()
            } else if w < 340.0 {
                format!("{n} selected")
            } else {
                format!("{n} layer{} selected", if n == 1 { "" } else { "s" })
            };
            ui.label(
                RichText::new(label)
                    .font(theme::font_bold(13.0))
                    .color(p.ink),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if action(ui, Icon::Next(true), "Alignment & Distribution", size).clicked() {
                    state.ms_align_open = true;
                }
                if action(ui, Icon::Delete, "Delete Selected", size).clicked() {
                    state.delete_selected_layers();
                }
                for (mode, tip) in [
                    (Exclude, "Group & Exclude"),
                    (Mask, "Group & Mask"),
                    (Normal, "Group"),
                ] {
                    if action(ui, Icon::GroupBox(mode), tip, size).clicked() {
                        state.create_group_from_selection(mode);
                    }
                }
                if n > 0 {
                    crate::rig::parent_button(ui, state, size);
                }
            });
        }
        return true;
    }
    if let Some(group) = state.selected().filter(|l| l.is_group) {
        let mut name = group.name.clone();
        if widgets::icon_button(ui, Icon::ArrowLeft, false, "Deselect").clicked() {
            state.select_layer(None);
            return true;
        }
        let rename = ui.add(
            egui::TextEdit::singleline(&mut name)
                .desired_width((ui.available_width() - 200.0).clamp(46.0, 200.0))
                .font(theme::font_semibold(13.0)),
        );
        state.update_selected_group_name(name, rename.gained_focus(), rename.lost_focus());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::icon_button(ui, Icon::Delete, false, "Delete Group").clicked() {
                state.delete_selected_layers();
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("✎ Edit Group").color(p.accent).strong())
                        .stroke(egui::Stroke::new(1.0, p.accent.gamma_multiply(0.45))),
                )
                .clicked()
            {
                state.enter_selected_group();
            }
            if widgets::icon_button(ui, Icon::Group, false, "Ungroup").clicked() {
                state.ungroup_selected();
            }
        });
        return true;
    }
    if !state.group_path.is_empty() {
        let mut depth = None;
        let width = (ui.available_width() - 124.0).max(70.0);
        egui::ScrollArea::horizontal()
            .id_salt("breadcrumbs")
            .max_width(width)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .small_button(format!("« {}", state.project.title))
                        .clicked()
                    {
                        depth = Some(0);
                    }
                    for (i, id) in state.group_path.iter().enumerate() {
                        ui.label("‹");
                        if ui
                            .small_button(state.layer_name(id).unwrap_or("Group"))
                            .clicked()
                        {
                            depth = Some(i + 1);
                        }
                    }
                });
            });
        if let Some(depth) = depth {
            state.set_group_path(state.group_path[..depth].to_vec());
            state.select_layer(None);
        }
        if ui.small_button("+ New Sub-Group").clicked() {
            state.create_empty_group();
        }
        return true;
    }
    false
}

fn update_inspector_selection(
    selected_layer: &Option<String>,
    previous_selection: &mut Option<String>,
    inspector_open: &mut bool,
    tab: &mut InspectorTab,
    multi_select_active: bool,
) {
    if multi_select_active {
        previous_selection.clone_from(selected_layer);
        *inspector_open = false;
        return;
    }

    if selected_layer == previous_selection {
        return;
    }

    previous_selection.clone_from(selected_layer);
    if selected_layer.is_some() {
        *inspector_open = true;
        if !matches!(
            *tab,
            InspectorTab::Drawing
                | InspectorTab::EditShape
                | InspectorTab::Camera
                | InspectorTab::Audio
                | InspectorTab::Add
                | InspectorTab::Transform
        ) {
            *tab = InspectorTab::LayerActions;
        }
    } else {
        *inspector_open = false;
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(dead_code)]
enum LibrarySection {
    #[default]
    Projects,
    Templates,
    Elements,
    Trash,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(dead_code)]
enum ProjectSort {
    #[default]
    Date,
    Name,
    Fps,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HeaderAction {
    OpenProject,
    Settings,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum ProjectCardAction {
    Open(String),
    Rename(String),
    Duplicate(String),
    Delete(String),
    Toggle(String),
}

pub(crate) struct MotionApp {
    preferences: Option<preferences::Settings>,
    connections: connect::Panel,
    remote: remote::Client,
    feed: home::Feed,
    library: library::Library,
    pub(crate) page: ProjectPage,
    pub(crate) editor: Option<EditorState>,
    pub(crate) project_name: String,
    composition: composition::Composition,
    create_dialog: bool,
    search_text: String,
    sidebar_override: Option<bool>,
    library_section: LibrarySection,
    project_sort: ProjectSort,
    settings_open: bool,
    low_quality_preview: bool,
    default_duration: String,
    audio_resampling: String,
    inspector_open: bool,
    inspector_selection: Option<String>,
    status: String,
    theme_mode: theme::ThemeMode,
    previous_frame: Instant,
    sound: crate::audio::Playback,
    videos: crate::media::Videos,
    available_storage: Option<u64>,
    output: output::Queue,
    exit: leave::Exit,
    session_sync_enabled: bool,
    projects: Vec<serde_json::Value>,
    projects_loaded: bool,
}

impl Default for MotionApp {
    fn default() -> Self {
        Self {
            preferences: None,
            connections: Default::default(),
            remote: Default::default(),
            feed: Default::default(),
            library: Default::default(),
            page: ProjectPage::Home,
            editor: None,
            project_name: "Untitled Project".to_owned(),
            composition: Default::default(),
            create_dialog: false,
            search_text: String::new(),
            sidebar_override: None,
            library_section: LibrarySection::Projects,
            project_sort: ProjectSort::Date,
            settings_open: false,
            low_quality_preview: false,
            default_duration: "2s".to_owned(),
            audio_resampling: "ULTRA".to_owned(),
            inspector_open: false,
            inspector_selection: None,
            status: String::new(),
            theme_mode: theme::ThemeMode::System,
            previous_frame: Instant::now(),
            sound: Default::default(),
            videos: Default::default(),
            available_storage: None,
            output: Default::default(),
            exit: Default::default(),
            session_sync_enabled: false,
            projects: Vec::new(),
            projects_loaded: false,
        }
    }
}

impl MotionApp {
    fn filtered_projects(&self) -> Vec<serde_json::Value> {
        let query = self.search_text.trim().to_ascii_lowercase();
        let trash =
            self.page == ProjectPage::Projects && self.library_section == LibrarySection::Trash;
        let elements =
            self.page == ProjectPage::Projects && self.library_section == LibrarySection::Elements;
        let source = if trash {
            &self.library.trash
        } else {
            &self.projects
        };
        let mut projects: Vec<_> = source
            .iter()
            .filter(|p| trash || (p["element"] == true) == elements)
            .filter(|project| {
                query.is_empty()
                    || project["title"]
                        .as_str()
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                        .contains(&query)
                    || project["width"].to_string().contains(&query)
                    || project["height"].to_string().contains(&query)
            })
            .cloned()
            .collect();
        match self.project_sort {
            ProjectSort::Date => projects.sort_by(|left, right| {
                right["updated"]
                    .as_u64()
                    .cmp(&left["updated"].as_u64())
                    .then_with(|| {
                        left["title"]
                            .as_str()
                            .unwrap_or_default()
                            .cmp(right["title"].as_str().unwrap_or_default())
                    })
            }),
            ProjectSort::Name => projects.sort_by(|left, right| {
                left["title"]
                    .as_str()
                    .unwrap_or_default()
                    .cmp(right["title"].as_str().unwrap_or_default())
            }),
            ProjectSort::Fps => {
                projects.sort_by_key(|project| std::cmp::Reverse(project_fps(project)))
            }
        }
        projects
    }

    fn install_project(
        &mut self,
        ctx: &egui::Context,
        (project, document): (Project, String),
        project_path: Option<PathBuf>,
        status: impl Into<String>,
    ) {
        self.remote.document = document;
        self.remote.conflict = false;
        self.library.cancel();
        self.create_dialog = false;
        self.exit = leave::Exit::default();
        self.composition.installed(&project);
        self.project_name = project.title.clone();
        let mut editor = EditorState::new(project, project_path);
        editor.show_grid = !crate::mobile::stacked(ctx.content_rect().size());
        load_image_previews(ctx, &mut editor);
        inspector::load_fill_previews(ctx, &mut editor);
        self.editor = Some(editor);
        self.inspector_selection = None;
        self.page = ProjectPage::Editor;
        self.status = status.into();
        self.session_sync_enabled = true;
        self.projects_loaded = false;
    }

    fn refresh_projects(&mut self, _ctx: &egui::Context) {
        {
            match crate::server::ui_projects() {
                Ok(result) => {
                    self.apply_library(result);
                }
                Err(error) => {
                    self.projects_loaded = true;
                    self.status = format!("Could not list projects: {error}");
                }
            }
        }
    }

    fn open_library_project(&mut self, ctx: &egui::Context, id: &str) {
        match crate::server::snapshot(|| crate::server::open_project_from_library(id)) {
            Ok(project) => self.install_project(
                ctx,
                project,
                Some(active_session_path()),
                "Opened project from library",
            ),
            Err(error) => self.status = format!("Could not open project: {error}"),
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let system_theme = ctx.input(|input| input.raw.system_theme);
        theme::apply_mode(ctx, self.theme_mode, system_theme);
    }

    fn open_shared_project(&mut self, ctx: &egui::Context) {
        match crate::server::snapshot(crate::server::active_project) {
            Ok(project) => self.install_project(
                ctx,
                project,
                Some(active_session_path()),
                "Opened active shared project",
            ),
            Err(error) => self.status = format!("Could not open shared project: {error}"),
        }
    }

    fn open_project(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "android")]
        crate::android::request(ctx, crate::android::Import::Project);
        #[cfg(not(target_os = "android"))]
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ExoAlight project ZIP", &["zip"])
            .pick_file()
        {
            self.import_zip(ctx, path);
        }
    }

    fn import_zip(&mut self, ctx: &egui::Context, path: PathBuf) {
        match crate::archive::read_upload(&path)
            .and_then(|p| crate::server::snapshot(|| crate::server::import_project(p)))
        {
            Ok(project) => self.install_project(
                ctx,
                project,
                Some(active_session_path()),
                format!("Opened and shared {}", path.display()),
            ),
            Err(error) => self.status = format!("Open failed: {error}"),
        }
    }

    fn save_to_session(&mut self, _ctx: &egui::Context) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if !self.project_name.trim().is_empty() {
            editor.project.title = self.project_name.trim().to_owned();
        }
        if let Err(error) = editor.sync_project() {
            self.status = format!("Could not prepare project for saving: {error}");
            return;
        }
        match self.remote.save(&editor.project) {
            Ok(()) => {
                editor.dirty = false;
                self.session_sync_enabled = true;
                self.status = "Saved shared project".to_owned();
            }
            Err(error) => self.status = format!("Session save failed: {error}"),
        }
    }

    fn home_ui(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context) {
        let palette = theme::palette();
        let settings_was_open = self.settings_open;
        let before_page = self.page;
        let root_width = ctx.input(|input| input.content_rect().width());
        let mobile_layout = is_home_mobile_layout(root_width);
        let create_shortcut = ctx.input(|input| {
            input.key_pressed(egui::Key::N) && input.modifiers == egui::Modifiers::NONE
        });
        if create_shortcut
            && !ctx.egui_wants_keyboard_input()
            && !self.settings_open
            && !self.create_dialog
            && !self.library.has_prompt()
            && self.feed.lesson.is_none()
            && self.feed.info.is_none()
            && !self.feed.profile
        {
            self.create_dialog = true;
        }
        let mut header_action = None;
        if mobile_layout {
            egui::Panel::top("library_header_mobile")
                .default_size(56.)
                .size_range(56.0..=56.0)
                .resizable(false)
                .frame(egui::Frame::NONE.fill(home::paper()))
                .show(root_ui, |ui| home::header(ui, self));
        } else {
            let collapsed_target = sidebar_collapsed_for_width(root_width, self.sidebar_override);
            let mut sidebar_target = collapsed_target;
            let collapse_progress = ctx.animate_bool_with_time_and_easing(
                root_ui.make_persistent_id("library-sidebar-collapse"),
                collapsed_target,
                0.22,
                egui::emath::easing::cubic_out,
            );
            let sidebar_width = egui::lerp(
                SIDEBAR_EXPANDED_WIDTH..=SIDEBAR_COLLAPSED_WIDTH,
                collapse_progress,
            );
            egui::Panel::left("library_navigation")
                .default_size(sidebar_width)
                .size_range(sidebar_width..=sidebar_width)
                .resizable(false)
                .show(root_ui, |ui| {
                    draw_desktop_navigation(
                        ui,
                        &mut self.page,
                        &mut sidebar_target,
                        collapse_progress,
                        &mut self.settings_open,
                        &mut self.create_dialog,
                        self.projects.len(),
                    );
                });
            if sidebar_target != collapsed_target {
                self.sidebar_override = Some(sidebar_target);
            }
            egui::Panel::top("library_header")
                .default_size(64.0)
                .size_range(64.0..=64.0)
                .resizable(false)
                .frame(
                    egui::Frame::NONE
                        .fill(palette.panel)
                        .inner_margin(egui::Margin::ZERO),
                )
                .show(root_ui, |ui| {
                    header_action = draw_header(
                        ui,
                        &self.remote,
                        &mut self.connections,
                        &mut self.search_text,
                        &mut self.settings_open,
                    );
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root_ui, |ui| {
                let area = ui.available_rect_before_wrap();
                ui.painter().rect_filled(area, 0, home::paper());
                let mut content = area;
                if mobile_layout {
                    content.max.y = (area.bottom() - 72.).max(area.top());
                }
                let mut body = ui.new_child(egui::UiBuilder::new().max_rect(content));
                body.set_clip_rect(content);
                let page = self.page;
                egui::ScrollArea::vertical()
                    .id_salt(("home-page", page as u8))
                    .auto_shrink([false, false])
                    .show(&mut body, |ui| {
                        if self.library.busy {
                            ui.disable();
                        }
                        draw_content(ui, ctx, self);
                        ui.add_space(34.);
                    });
                if mobile_layout {
                    let rect = egui::Rect::from_min_max(
                        egui::pos2(area.left(), content.bottom()),
                        area.max,
                    );
                    let mut foot = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    home::navigation(&mut foot, self);
                }
            });
        if let Some(action) = header_action {
            match action {
                HeaderAction::OpenProject => self.open_project(ctx),
                HeaderAction::Settings => self.settings_open = true,
            }
        }
        if before_page != self.page && self.page != ProjectPage::Projects {
            self.library.cancel();
        }
        self.confirm_library(ctx);
        home::overlays(ctx, self);
        composition::create(ctx, self);
        let settings_just_opened = !settings_was_open && self.settings_open;
        let _ = draw_settings_drawer(ctx, self, settings_just_opened);
    }

    fn editor_ui(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context, dt: f32) {
        // Prevent home settings drawer scrim from leaking into editor.
        self.settings_open = false;
        let Some(state) = self.editor.as_mut() else {
            self.page = ProjectPage::Home;
            return;
        };
        crate::media::poll(ctx, state);
        crate::fonts::poll(ctx, state);
        let editor_width = root_ui.available_width();
        let mobile_layout = crate::mobile::stacked(ctx.content_rect().size());
        let editor_rect = ctx.content_rect();
        let editor_widths = responsive_editor_widths(editor_width);
        let compact_layout = editor_widths.left_rail < 48.0;
        let inspector_panel_id = if compact_layout {
            "inspector_panel_compact"
        } else {
            "inspector_panel_wide"
        };
        if !state.editing_keys()
            || state.selected_layer != self.inspector_selection
            || state.is_multi()
        {
            state.key_selection = None;
        }
        update_inspector_selection(
            &state.selected_layer,
            &mut self.inspector_selection,
            &mut state.inspector_open,
            &mut state.tab,
            state.multi_select_mode || state.selected_ids.len() > 1,
        );
        self.inspector_open = state.inspector_open;
        if !ctx.egui_wants_keyboard_input() {
            // A shortcut and its modifier release may arrive in the same frame.
            // Match the key event itself, checking Shift+Z before Z.
            ctx.input_mut(|input| {
                let command = egui::Modifiers::COMMAND;
                if input.consume_key(command | egui::Modifiers::SHIFT, egui::Key::Z)
                    || input.consume_key(command, egui::Key::Y)
                {
                    state.redo();
                } else if input.consume_key(command, egui::Key::Z) {
                    state.undo();
                } else if state.timeline_drag_start.is_none() {
                    for (key, step) in [(egui::Key::ArrowLeft, -1), (egui::Key::ArrowRight, 1)] {
                        if input.consume_key(egui::Modifiers::NONE, key) {
                            state.seek_frame(state.frame(state.playhead_sec) + step);
                        }
                    }
                }
            });
        }
        self.composition.tick(state, dt);
        let effective = state.effective_preview_scale();
        self.videos.preview_scale = if self.low_quality_preview {
            effective.min(0.5)
        } else {
            effective
        };
        let status_message = if self.status.is_empty() {
            state.status.clone().unwrap_or_default()
        } else {
            self.status.clone()
        };
        if state.playing {
            let mut next = self.sound.advance(state, dt);
            if next >= state.duration_sec {
                next = if state.looping {
                    0.0
                } else {
                    state.duration_sec
                };
                state.playing = state.looping;
            }
            if next != state.playhead_sec {
                state.seek(next);
            }
            if state.playing {
                state.timeline_offset_sec = self.sound.subframe();
            }
        }
        if state.dirty && !self.project_name.trim().is_empty() {
            state.project.title = self.project_name.trim().to_owned();
        }

        if !mobile_layout {
            egui::Panel::left("left_tool_rail")
                .default_size(editor_widths.left_rail)
                .size_range(editor_widths.left_rail..=editor_widths.left_rail)
                .resizable(false)
                .frame(
                    egui::Frame::NONE
                        .fill(theme::palette().panel)
                        .inner_margin(egui::Margin {
                            left: if compact_layout { 4 } else { 7 },
                            right: if compact_layout { 4 } else { 7 },
                            top: 10,
                            bottom: 12,
                        }),
                )
                .show(root_ui, |ui| {
                    let short = ui.available_height() < 500.;
                    let mut tools = |ui: &mut egui::Ui| {
                        ui.spacing_mut().item_spacing.y = 7.0;
                        if widgets::icon_button(ui, widgets::Icon::Back, false, "Back to Projects")
                            .clicked()
                        {
                            self.exit.to_library = true;
                        }
                        ui.add_space(11.0);
                        if widgets::icon_button(ui, widgets::Icon::Mask, false, "Open Drawing Mode")
                            .clicked()
                        {
                            inspector::open_drawing(state);
                        }
                        if widgets::icon_button(
                            ui,
                            widgets::Icon::Grid,
                            state.show_grid,
                            "Toggle Grid Overlay",
                        )
                        .clicked()
                        {
                            state.show_grid = !state.show_grid;
                        }
                        let menu =
                            widgets::icon_button(ui, widgets::Icon::Layers, false, "Layer Menu");
                        timeline::layer_menu(&menu, state);
                        if widgets::icon_button(
                            ui,
                            crate::preview::camera_icon(state.camera_view),
                            state.camera_view,
                            "Active Camera View",
                        )
                        .clicked()
                        {
                            state.camera_view = !state.camera_view;
                        }
                        let (zoom_in, zoom_out) = widgets::zoom_pill(ui, state.zoom_pct);
                        if zoom_in {
                            state.zoom_pct = state.zoom_pct.saturating_add(10).min(300);
                        }
                        if zoom_out {
                            state.zoom_pct = state.zoom_pct.saturating_sub(10).max(40);
                        }
                        ui.add_space(11.0);
                        let can_undo = !state.undo_stack.is_empty();
                        if ui
                            .add_enabled_ui(can_undo, |ui| {
                                widgets::icon_button(
                                    ui,
                                    widgets::Icon::Undo,
                                    false,
                                    if can_undo { "Undo" } else { "Nothing to undo" },
                                )
                            })
                            .inner
                            .clicked()
                        {
                            state.undo();
                        }
                        let can_redo = !state.redo_stack.is_empty();
                        if ui
                            .add_enabled_ui(can_redo, |ui| {
                                widgets::icon_button(
                                    ui,
                                    widgets::Icon::Redo,
                                    false,
                                    if can_redo { "Redo" } else { "Nothing to redo" },
                                )
                            })
                            .inner
                            .clicked()
                        {
                            state.redo();
                        }
                        if widgets::icon_button(ui, widgets::Icon::Keyframe, false, "Add keyframe")
                            .clicked()
                        {
                            inspector::keyframe(state);
                        }
                        if widgets::icon_button(
                            ui,
                            widgets::Icon::Curve,
                            state.transform_curve_open,
                            "Curve editor",
                        )
                        .clicked()
                        {
                            inspector::open_curve(state);
                        }
                        if short {
                            ui.add_space(4.);
                        }
                        let layout = if short {
                            egui::Layout::top_down(egui::Align::Center)
                        } else {
                            egui::Layout::bottom_up(egui::Align::Center)
                        };
                        ui.with_layout(layout, |ui| {
                            if widgets::icon_button(
                                ui,
                                if state.playing {
                                    widgets::Icon::Pause
                                } else {
                                    widgets::Icon::PlayOutline
                                },
                                state.playing,
                                "Play / Pause",
                            )
                            .clicked()
                            {
                                state.playing = !state.playing;
                            }
                        });
                    };
                    if short {
                        egui::ScrollArea::vertical()
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, tools);
                    } else {
                        tools(ui);
                    }
                    let rail_rect = ui.clip_rect();
                    ui.painter().line_segment(
                        [
                            egui::Pos2::new(rail_rect.right() - 1.0, rail_rect.top()),
                            egui::Pos2::new(rail_rect.right() - 1.0, rail_rect.bottom()),
                        ],
                        egui::Stroke::new(1.0, theme::palette().border),
                    );
                });

            egui::Panel::right("right_tab_rail")
                .default_size(editor_widths.right_rail)
                .size_range(editor_widths.right_rail..=editor_widths.right_rail)
                .frame(egui::Frame::NONE.fill(theme::palette().panel_alt))
                .resizable(false)
                .show(root_ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                        ui.add_space(10.0);
                        ui.spacing_mut().item_spacing.y =
                            if ui.available_height() < 360. { 1. } else { 7. };
                        if widgets::icon_button(ui, widgets::Icon::Close, false, "Toggle inspector")
                            .clicked()
                        {
                            state.inspector_open = !state.inspector_open;
                            self.inspector_open = state.inspector_open;
                        }
                        use state::LayerKind;
                        use widgets::Icon;
                        if state.tab == InspectorTab::Add && state.inspector_open {
                            use state::AddSubTab;
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for (tab, icon, label) in [
                                    (AddSubTab::Shape, Icon::EditShape, "Shape"),
                                    (AddSubTab::Media, Icon::Media, "Media"),
                                    (AddSubTab::Audio, Icon::Music, "Audio"),
                                    (AddSubTab::Object, Icon::Null, "Object"),
                                    (AddSubTab::Template, Icon::Template, "Template"),
                                ] {
                                    if widgets::tab_button(ui, icon, label, state.add_tab == tab)
                                        .clicked()
                                    {
                                        state.add_tab = tab;
                                    }
                                }
                                ui.add_space(
                                    (ui.clip_rect().bottom() - ui.cursor().top() - 220.).max(0.),
                                );
                                for (icon, label) in [
                                    (Icon::Drawing, "Draw"),
                                    (Icon::Polygon, "Vector"),
                                    (Icon::Text, "Text"),
                                ] {
                                    if widgets::tab_button(ui, icon, label, false).clicked() {
                                        inspector::insert_tool(state, icon);
                                    }
                                }
                            });
                            return;
                        }
                        let kind = state.selected().map(|l| l.kind);
                        let visual =
                            !matches!(kind, None | Some(LayerKind::Null | LayerKind::Camera));
                        let short = ui.available_height() < 475.;
                        for (tab, icon, label, show) in [
                            (InspectorTab::Info, Icon::More, "Info", kind.is_some()),
                            (
                                InspectorTab::BorderShadow,
                                Icon::BorderShadow,
                                "Border",
                                visual,
                            ),
                            (InspectorTab::ColorFill, Icon::ColorFill, "Fill", visual),
                            (InspectorTab::Blending, Icon::Blend, "Blend", visual),
                            (
                                InspectorTab::Effects,
                                Icon::Effects,
                                "Effects",
                                kind.is_some(),
                            ),
                            (
                                InspectorTab::Camera,
                                Icon::Camera,
                                "Camera",
                                kind == Some(LayerKind::Camera),
                            ),
                            (
                                InspectorTab::EditShape,
                                Icon::EditShape,
                                "Edit",
                                matches!(kind, Some(LayerKind::Shape | LayerKind::Text)),
                            ),
                            (
                                InspectorTab::Transform,
                                Icon::Transform,
                                "Move",
                                kind.is_some(),
                            ),
                            (InspectorTab::LayerActions, Icon::Layers, "Layer", true),
                        ] {
                            if !show || state.is_multi() {
                                continue;
                            }
                            let active = state.inspector_open && state.tab == tab;
                            let response = if short {
                                widgets::icon_button(ui, icon, active, label)
                            } else {
                                widgets::tab_button(ui, icon, label, active)
                            };
                            if response.clicked() {
                                state.tab = tab;
                                state.transform_curve_open = false;
                                state.inspector_open = true;
                                self.inspector_open = true;
                            }
                        }
                        if ui.available_height() < 52. {
                            return;
                        }
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                            ui.add_space(10.);
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                            widgets::paint_icon(
                                ui.painter(),
                                widgets::Icon::Brand,
                                rect.shrink(8.0),
                                theme::palette().text_dim,
                            );
                        });
                    });
                });
        }

        if self.inspector_open && state.inspector_open && !mobile_layout {
            egui::Panel::right(inspector_panel_id)
                .default_size(editor_widths.inspector_default)
                .size_range(editor_widths.inspector_min..=editor_widths.inspector_max)
                .resizable(true)
                .frame(egui::Frame::NONE)
                .show(root_ui, |ui| inspector::draw(ui, state));
        }

        egui::Panel::top("editor_header")
            .default_size(42.0)
            .size_range(42.0..=42.0)
            .frame(
                egui::Frame::NONE
                    .fill(if state.is_multi() {
                        theme::palette().mint
                    } else if mobile_layout
                        && state.inspector_open
                        && !matches!(state.tab, InspectorTab::LayerActions | InspectorTab::Add)
                    {
                        theme::palette().surface
                    } else {
                        theme::palette().panel
                    })
                    .inner_margin(egui::Margin::symmetric(
                        if mobile_layout {
                            5
                        } else if state.is_multi() {
                            8
                        } else {
                            14
                        },
                        0,
                    )),
            )
            .show(root_ui, |ui| {
                let palette = theme::palette();
                ui.horizontal_centered(|ui| {
                    // On the smallest phones let the live MCP badge double as
                    // the connection control so the action still fits.
                    let badge_button = mobile_layout && editor_width < 310. && self.remote.active();
                    if mobile_layout {
                        ui.spacing_mut().item_spacing.x = 2.;
                        if crate::text_tool::editing(state) {
                            crate::text_tool::header(ui, state);
                            return;
                        }
                        state.text_ui = Default::default();
                        if state.is_multi() {
                            selection_header(ui, state);
                            return;
                        }
                        if widgets::icon_button(ui, widgets::Icon::ArrowLeft, false, "Back")
                            .clicked()
                        {
                            if state.inspector_open {
                                crate::mobile::back(state);
                            } else if !state.group_path.is_empty() {
                                let mut path = state.group_path.clone();
                                path.pop();
                                state.set_group_path(path);
                                state.select_layer(None);
                            } else {
                                self.exit.to_library = true;
                            }
                        }
                        let focused = state.inspector_open;
                        let selected = state.selected_layer.is_some();
                        let tool = focused
                            && !matches!(state.tab, InspectorTab::LayerActions | InspectorTab::Add);
                        let title = if tool {
                            inspector::panel_title(state)
                        } else if let Some(layer) = state.selected() {
                            layer.name.as_str()
                        } else if let Some(id) = state.group_path.last() {
                            state.layer_name(id).unwrap_or("Group")
                        } else {
                            &self.project_name
                        };
                        let browser = focused && state.tab == InspectorTab::Browser;
                        if browser && state.effect_browser_category.is_some() {
                            ui.painter().text(
                                ui.max_rect().center(),
                                egui::Align2::CENTER_CENTER,
                                title,
                                theme::font_regular(16.),
                                palette.text,
                            );
                            return;
                        }
                        let media = state
                            .selected()
                            .is_some_and(|layer| layer.kind == state::LayerKind::Media);
                        let show_delete = media || editor_width >= 300.;
                        let vector = crate::vector::editing(state);
                        let reserve = if vector {
                            82.
                        } else if tool && state.tab != InspectorTab::Transform {
                            0.
                        } else if focused && media && state.tab != InspectorTab::Add {
                            112.
                        } else if focused
                            && selected
                            && state.tab != InspectorTab::Add
                            && !show_delete
                        {
                            40.
                        } else {
                            76.
                        };
                        let main_controls = !vector
                            && !browser
                            && (!tool || state.tab == InspectorTab::Transform)
                            && (!focused || !selected || state.tab == InspectorTab::Add);
                        let width = (ui.available_width()
                            - reserve
                            - if main_controls && !badge_button {
                                52.
                            } else {
                                0.
                            })
                        .max(24.);
                        if badge_button && main_controls {
                            let slot = ui.available_rect_before_wrap();
                            let badge = egui::Rect::from_min_size(
                                egui::pos2(slot.left(), slot.center().y + 2.),
                                Vec2::new(width.min(132.), 18.),
                            );
                            if ui
                                .interact(
                                    badge,
                                    ui.scope_id().with("live-mcp"),
                                    egui::Sense::click(),
                                )
                                .clicked()
                            {
                                self.connections.open_panel();
                            }
                        }
                        if !tool && !selected && state.group_path.is_empty() {
                            composition::title(
                                ui,
                                width,
                                &mut self.project_name,
                                state,
                                Some(&self.remote),
                            );
                        } else {
                            let label = egui::Label::new(
                                RichText::new(title)
                                    .font(theme::font_medium(14.))
                                    .color(palette.text),
                            )
                            .truncate();
                            ui.allocate_ui_with_layout(
                                Vec2::new(width, 36.),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    if self.remote.active() {
                                        let r = ui.max_rect();
                                        let mut line = r;
                                        line.max.y = r.center().y + 2.;
                                        ui.scope_builder(
                                            egui::UiBuilder::new().max_rect(line).layout(
                                                egui::Layout::left_to_right(egui::Align::Center),
                                            ),
                                            |ui| ui.add(label),
                                        );
                                        let status = egui::Rect::from_min_size(
                                            line.left_bottom(),
                                            Vec2::new(r.width().min(132.), 16.),
                                        );
                                        self.remote.badge(ui, status, true);
                                    } else {
                                        ui.add(label);
                                    }
                                },
                            );
                        }
                        if vector {
                            let r = egui::Rect::from_center_size(
                                ui.max_rect().right_center() - Vec2::X * 40.,
                                Vec2::new(78., 32.),
                            );
                            crate::vector::header(ui, state, r);
                            return;
                        }
                        if browser || (tool && state.tab != InspectorTab::Transform) {
                            return;
                        }
                        if focused && selected && state.tab != InspectorTab::Add {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if media {
                                        crate::media_actions::menu(ui, state);
                                    }
                                    crate::rig::parent_button(ui, state, 34.);
                                    if show_delete
                                        && widgets::icon_button(
                                            ui,
                                            widgets::Icon::Delete,
                                            false,
                                            "Delete layer",
                                        )
                                        .clicked()
                                    {
                                        state.delete_selected_layers();
                                    }
                                },
                            );
                            return;
                        }
                    } else {
                        if selection_header(ui, state) {
                            return;
                        }
                        let media = state
                            .selected()
                            .is_some_and(|layer| layer.kind == state::LayerKind::Media);
                        let reserve = if media { 262. } else { 237. };
                        let width = (ui.available_width() - reserve).clamp(45., 245.);
                        composition::title(ui, width, &mut self.project_name, state, None);
                        let label = state
                            .selected()
                            .map_or("No layer selected", |l| l.name.as_str());
                        let text_width = ui
                            .painter()
                            .layout_no_wrap(
                                label.to_owned(),
                                theme::font_semibold(10.5),
                                palette.accent,
                            )
                            .size()
                            .x;
                        let width = (ui.available_width()
                            - if media {
                                228.
                            } else if state.selected_layer.is_some() {
                                184.
                            } else {
                                150.
                            })
                        .min(text_width + 18.)
                        .clamp(30.0, 175.0);
                        if ui
                            .add_sized(
                                [width, 20.0],
                                egui::Button::new(
                                    RichText::new(label)
                                        .font(theme::font_semibold(10.5))
                                        .color(palette.accent),
                                )
                                .truncate()
                                .fill(palette.accent.gamma_multiply(0.10))
                                .stroke(egui::Stroke::new(1., palette.accent.gamma_multiply(0.3)))
                                .corner_radius(12.0),
                            )
                            .on_hover_text("Layer Info")
                            .clicked()
                        {
                            state.tab = InspectorTab::Info;
                            state.inspector_open = true;
                        }
                        if media {
                            crate::media_actions::menu(ui, state);
                        }
                        if state.selected_layer.is_some() && ui.available_width() >= 114. {
                            crate::rig::parent_button(ui, state, 34.);
                        }
                        if self.remote.active() {
                            let mut area = ui.available_rect_before_wrap();
                            area.max.x -= 140.;
                            self.remote.badge(ui, area, area.width() < 187.);
                        }
                    }
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.composition.buttons(ui, state);
                            if badge_button {
                                if self.connections.open {
                                    state.playing = false;
                                }
                                return;
                            }
                            let (_, rect) = ui.allocate_space(egui::vec2(44., 32.));
                            if self.connections.trigger(ui, rect) {
                                state.playing = false;
                            }
                        });
                    });
                });
                let clip_rect = ui.clip_rect();
                let bottom = ui.max_rect().bottom();
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(clip_rect.left(), bottom),
                        egui::Pos2::new(clip_rect.right(), bottom),
                    ],
                    egui::Stroke::new(1.0, palette.border),
                );
            });

        if !mobile_layout {
            let min_height = if editor_rect.height() < 480. && root_ui.available_width() >= 368. {
                148.
            } else {
                190.
            };
            let tablet = editor_rect.width() <= 1100. && editor_rect.height() >= 610.;
            let initial_height = if tablet {
                (editor_rect.height() * 0.44).min(360.)
            } else {
                (editor_rect.height() * 0.34).min(268.)
            };
            egui::Panel::bottom("timeline_panel")
                .default_size(initial_height.max(min_height))
                .frame(egui::Frame::NONE)
                .size_range(min_height..=(editor_rect.height() * 0.55).max(min_height))
                .resizable(true)
                .show(root_ui, |ui| timeline::draw(ui, state));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root_ui, |ui| {
                if mobile_layout {
                    crate::mobile::workspace(ui, state, &mut self.videos)
                } else {
                    self.videos.update(ctx, state);
                    viewport::draw(ui, state)
                }
            });
        if state.playing {
            ctx.request_repaint();
        }
        if let Some(action) =
            self.composition
                .overlays(ctx, state, &status_message, self.available_storage)
        {
            match action {
                composition::Action::Save | composition::Action::Session => {
                    self.save_to_session(ctx)
                }
                composition::Action::Export(format, width, height) => {
                    self.export_composition(ctx, format, width, height)
                }
            }
        }
    }
}

#[cfg(any(test, target_os = "android"))]
fn apply_safe_area(raw: &mut egui::RawInput, pixels: [i32; 4], zoom: f32) {
    let scale = raw.viewport().native_pixels_per_point.unwrap_or(1.) * zoom;
    let [left, top, right, bottom] = pixels.map(|v| v.max(0) as f32 / scale.max(0.1));
    let mut safe = egui::SafeAreaInsets::default();
    safe.0.left = left;
    safe.0.top = top;
    safe.0.right = right;
    safe.0.bottom = bottom;
    raw.safe_area_insets = Some(safe);
}

// egui panels use the root viewport, while popups use content_rect. Give
// both the same origin without changing Android pointer coordinates.
#[cfg(any(test, target_os = "android"))]
fn android_content(root: &mut egui::Ui) -> egui::Ui {
    let safe = root.ctx().content_rect().intersect(root.max_rect());
    root.painter()
        .rect_filled(root.max_rect(), 0, Color32::from_rgb(18, 21, 32));
    let mut child = root.new_child(egui::UiBuilder::new().max_rect(safe));
    child.set_clip_rect(safe);
    child
}

impl eframe::App for MotionApp {
    #[cfg(target_os = "android")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Ok(area) = crate::android::SAFE_AREA.lock() {
            apply_safe_area(raw, *area, ctx.zoom_factor());
        }
    }

    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();
        #[cfg(target_os = "android")]
        let root_ui = &mut android_content(root_ui);
        let now = Instant::now();
        #[cfg(target_os = "android")]
        if let Some((kind, result)) = crate::android::poll() {
            match (kind, result) {
                (_, Err(error)) => self.status = error,
                (crate::android::Import::Project, Ok(Some(file))) => {
                    self.import_zip(&ctx, file.path.clone())
                }
                (crate::android::Import::Fill(id), Ok(Some(file))) => {
                    if let Some(editor) = self
                        .editor
                        .as_mut()
                        .filter(|e| e.selected_layer.as_ref() == Some(&id))
                    {
                        inspector::import_fill_path(&ctx, editor, &file.path);
                    }
                }
                (_, Ok(None)) => {}
            }
        }
        let dt = now.duration_since(self.previous_frame).as_secs_f32();
        self.previous_frame = now;
        if self.output.reviewing() {
            // The review covers the viewport. Don't keep rendering the editor
            // and its effects behind each decoded frame.
            self.sound.update(None);
            self.poll_output(&ctx);
            self.navigate_after_save(&ctx);
            return;
        }
        self.poll_view(&ctx);
        if self.page != ProjectPage::Editor && !self.projects_loaded {
            self.refresh_projects(&ctx);
        }
        self.apply_theme(&ctx);
        self.remote.tick(&ctx, self.feed.reduced);
        if self.page == ProjectPage::Editor && self.editor.is_some() {
            self.editor_ui(root_ui, &ctx, dt);
            if let Some(s) = self
                .editor
                .as_mut()
                .filter(|_| self.page == ProjectPage::Editor)
            {
                crate::media::overlay(&ctx, s);
            }
        } else {
            self.videos.clear();
            self.home_ui(root_ui, &ctx);
        }
        self.persist_preferences();
        self.sound.update(
            self.editor
                .as_mut()
                .filter(|_| self.page == ProjectPage::Editor),
        );
        if let Some(state) = self.editor.as_mut().filter(|s| {
            self.session_sync_enabled
                && !self.remote.conflict
                && s.dirty
                && s.timeline_drag_start.is_none()
                && !ctx.input(|i| i.pointer.any_down())
        }) {
            match state
                .sync_project()
                .and_then(|()| self.remote.save(&state.project))
            {
                Ok(()) => {
                    state.dirty = false;
                    self.exit.error = None;
                    state.status = Some("Synced to shared MCP session".to_owned());
                }
                Err(error) => {
                    state.status = Some(format!("Could not sync shared session: {error}"));
                    self.exit.error = state.status.clone();
                }
            }
        }
        self.poll_output(&ctx);
        self.navigate_after_save(&ctx);
        self.connections.show(
            &ctx,
            self.page != ProjectPage::Editor && !self.create_dialog,
        );
        self.conflict_dialog(&ctx);
    }
}

pub(crate) fn load_image_previews(ctx: &egui::Context, editor: &mut EditorState) {
    load_project_images(ctx, editor, 2048);
}

pub(crate) fn load_project_images(ctx: &egui::Context, editor: &mut EditorState, limit: u32) {
    if let Err(e) = crate::fonts::install(ctx, &editor.project) {
        editor.status = Some(e);
    }
    let mut layers = Vec::new();
    state::collect_layers(&editor.layers, &mut layers);
    for layer in layers {
        if editor.image_previews.contains_key(&layer.id) {
            continue;
        }
        let Some(source) = layer.source.as_deref() else {
            continue;
        };
        let loaded = if source.starts_with("data:image/") {
            let Some((header, payload)) = source.split_once(',') else {
                editor.status = Some(format!(
                    "Cannot preview {}. Malformed data URL.",
                    layer.name
                ));
                continue;
            };
            if !header.ends_with(";base64") {
                editor.status = Some(format!(
                    "Cannot preview {}. Unsupported data URL.",
                    layer.name
                ));
                continue;
            }

            crate::media::raw(payload).and_then(|bytes| crate::media::decode_image(&bytes))
        } else {
            let path = PathBuf::from(source);
            if !is_image(&path) {
                continue;
            }
            use std::io::Read;
            std::fs::File::open(&path)
                .and_then(|file| {
                    let mut bytes = Vec::new();
                    file.take(20 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
                    Ok(bytes)
                })
                .map_err(|error| error.to_string())
                .and_then(|bytes| crate::media::decode_image(&bytes))
        };
        match loaded {
            Ok(image) => {
                let dimensions = [image.width(), image.height()];
                let rgba = if dimensions[0].max(dimensions[1]) > limit {
                    image.thumbnail(limit, limit).into_rgba8()
                } else {
                    image.into_rgba8()
                };
                let color_image = egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                );
                let texture = ctx.load_texture(
                    layer.name.clone(),
                    color_image,
                    egui::TextureOptions::LINEAR,
                );
                editor
                    .image_previews
                    .insert(layer.id.clone(), (texture, dimensions));
            }
            Err(error) => {
                editor.status = Some(format!("Cannot preview {}. {error}", layer.name));
            }
        }
    }
}

fn is_image(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp"
            )
        })
}

fn active_session_path() -> PathBuf {
    std::env::var_os("EXOALIGHT_PROJECT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("exoalight-active-project.json"))
}

pub(crate) fn run_native(
    reused_port: Option<u16>,
    owner: bool,
    #[cfg(target_os = "android")] activity: android_activity::AndroidApp,
) -> eframe::Result<()> {
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        #[cfg(target_os = "android")]
        android_app: Some(activity),
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("ExoAlight")
            .with_app_id("ExoAlight")
            .with_icon(widgets::launcher_icon())
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([280.0, 420.0]),
        ..Default::default()
    };
    // Prefer OpenGL ES on Android for broader device compatibility (e.g. devices
    // with missing/unstable Vulkan drivers). Vulkan can still be selected by
    // setting WGPU_BACKEND=vulkan. Also cap limits to what low-end GPUs support.
    #[cfg(target_os = "android")]
    {
        let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
        setup.instance_descriptor.backends = eframe::egui_wgpu::wgpu::Backends::from_env()
            .unwrap_or(eframe::egui_wgpu::wgpu::Backends::GL);
        setup.device_descriptor = std::sync::Arc::new(|adapter| {
            let base_limits = if adapter.get_info().backend == eframe::egui_wgpu::wgpu::Backend::Gl {
                eframe::egui_wgpu::wgpu::Limits::downlevel_webgl2_defaults()
            } else {
                eframe::egui_wgpu::wgpu::Limits::default()
            };
            let adapter_limits = adapter.limits();
            let max_dim = adapter_limits
                .max_texture_dimension_2d
                .min(base_limits.max_texture_dimension_2d.max(4096))
                .max(2048);
            eframe::egui_wgpu::wgpu::DeviceDescriptor {
                label: Some("egui wgpu device"),
                required_limits: eframe::egui_wgpu::wgpu::Limits {
                    max_texture_dimension_2d: max_dim,
                    ..base_limits
                },
                ..Default::default()
            }
        });
        options.wgpu_options.wgpu_setup = eframe::egui_wgpu::WgpuSetup::CreateNew(setup);
    }
    eframe::run_native(
        "ExoAlight",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            let mut app = Box::<MotionApp>::default();
            app.load_preferences();
            app.apply_theme(&cc.egui_ctx);
            app.remote.reused_port = reused_port;
            let port = if owner {
                crate::server::configured_port().ok()
            } else {
                reused_port
            };
            app.connections.start(&cc.egui_ctx, port, owner);
            Ok(app)
        }),
    )
}

#[cfg(test)]
mod responsive_layout_tests {
    use super::{
        content_layout_widths, content_side_padding, desktop_header_control_rects,
        draw_settings_drawer, is_mobile_layout, mobile_template_layout, project_grid_layout,
        responsive_editor_widths, sidebar_collapsed_for_width, started_grid_layout,
        update_inspector_selection, MotionApp, CONTENT_SIDE_PADDING, MOBILE_TEMPLATE_RAIL_PADDING,
        MOBILE_TEMPLATE_RIGHT_PADDING, TEMPLATE_CIRCLE_ITEM_WIDTH, TEMPLATE_CIRCLE_RING_LEFT,
        TEMPLATE_CIRCLE_RING_RIGHT,
    };
    use crate::state::InspectorTab;
    use crate::theme::ThemeMode;
    use eframe::egui;

    #[test]
    fn theme_mode_follows_system_and_respects_manual_override() {
        assert_eq!(
            ThemeMode::System.resolve(Some(egui::Theme::Light)),
            egui::Theme::Light
        );
        assert_eq!(
            ThemeMode::System.resolve(Some(egui::Theme::Dark)),
            egui::Theme::Dark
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

    #[test]
    fn editor_panels_follow_compact_and_wide_breakpoints() {
        let compact = responsive_editor_widths(900.0);
        assert_eq!(compact.left_rail, 48.0);
        assert_eq!(compact.right_rail, 56.0);
        assert_eq!(compact.inspector_default, 256.0);

        let wide = responsive_editor_widths(1440.0);
        assert_eq!(wide.left_rail, 48.0);
        assert_eq!(wide.right_rail, 56.0);
        assert_eq!(wide.inspector_default, 310.0);
    }

    #[test]
    fn mobile_breakpoint_uses_phone_layout_without_changing_tablet_layout() {
        assert!(is_mobile_layout(375.0));
        assert!(is_mobile_layout(600.0));
        assert!(!is_mobile_layout(601.0));
    }

    #[test]
    fn home_header_and_content_share_responsive_side_padding() {
        for (viewport_width, expected_padding) in [
            (390.0, CONTENT_SIDE_PADDING[2]),
            (767.0, CONTENT_SIDE_PADDING[2]),
            (768.0, CONTENT_SIDE_PADDING[1]),
            (1023.0, CONTENT_SIDE_PADDING[1]),
            (1024.0, CONTENT_SIDE_PADDING[0]),
            (1440.0, CONTENT_SIDE_PADDING[0]),
        ] {
            assert_eq!(content_side_padding(viewport_width), expected_padding);
            let available_width = (viewport_width - 76.0).max(0.0);
            let (container, centering, side_padding, inner) =
                content_layout_widths(available_width, viewport_width);
            let header_right = centering + container - side_padding;
            let content_right = centering + side_padding + inner;
            assert!((header_right - content_right).abs() < 0.01);
            assert!((side_padding - expected_padding).abs() < 0.01);

            let mobile = viewport_width <= 767.0;
            let (project_columns, project_gap, project_width) = project_grid_layout(inner, mobile);
            assert!(
                project_columns as f32 * project_width
                    + project_gap * project_columns.saturating_sub(1) as f32
                    <= inner + 0.01
            );
            let (started_columns, started_gap, started_width) = started_grid_layout(inner, mobile);
            assert!(
                started_columns as f32 * started_width
                    + started_gap * started_columns.saturating_sub(1) as f32
                    <= inner + 0.01
            );
        }
    }

    #[test]
    fn desktop_header_controls_share_content_edges_and_vertical_center() {
        for (viewport_width, header_left, header_width) in [
            (768.0, 76.0, 692.0),
            (900.0, 76.0, 824.0),
            (1280.0, 76.0, 1204.0),
            (1440.0, 244.0, 1196.0),
        ] {
            let header_rect = egui::Rect::from_min_size(
                egui::Pos2::new(header_left, 0.0),
                egui::Vec2::new(header_width, 64.0),
            );
            let (_, _, menu) =
                desktop_header_control_rects(header_rect, viewport_width, 460.0, 112.0);
            let (_, centering, padding, inner) =
                content_layout_widths(header_width, viewport_width);
            let content_right = header_left + centering + padding + inner;
            assert!((menu.right() - content_right).abs() < 0.01);
            assert!((menu.center().y - header_rect.center().y).abs() < 0.01);
            assert!((menu.height() - 38.0).abs() < 0.01);
        }
    }

    #[test]
    fn sidebar_auto_collapses_for_tablets_and_respects_manual_override() {
        assert!(sidebar_collapsed_for_width(768.0, None));
        assert!(sidebar_collapsed_for_width(1024.0, None));
        assert!(sidebar_collapsed_for_width(1199.0, None));
        assert!(!sidebar_collapsed_for_width(1200.0, None));
        assert!(!sidebar_collapsed_for_width(1440.0, None));

        assert!(!sidebar_collapsed_for_width(1024.0, Some(false)));
        assert!(sidebar_collapsed_for_width(1440.0, Some(true)));
    }

    #[test]
    fn project_and_started_grids_fit_responsive_breakpoints_without_overflow() {
        for width in [375.0, 768.0, 1024.0, 1200.0, 1440.0] {
            let mobile = width <= 767.0;
            let (columns, gap, card_width) = project_grid_layout(width, mobile);
            assert!(columns >= 1 && columns <= 3);
            assert!(card_width >= 0.0);
            assert!(card_width * columns as f32 + gap * (columns - 1) as f32 <= width + 0.01);

            let (started_columns, started_gap, started_width) = started_grid_layout(width, mobile);
            assert!(started_columns >= 1 && started_columns <= 2);
            assert!(
                started_width * started_columns as f32 + started_gap * (started_columns - 1) as f32
                    <= width + 0.01
            );
        }
    }

    #[test]
    fn mobile_template_rail_keeps_visible_circles_inside_its_edges() {
        for width in [314.0, 326.0, 342.0, 362.0, 390.0] {
            let (visible_items, gap) = mobile_template_layout(width);
            let last_circle_right = MOBILE_TEMPLATE_RAIL_PADDING
                + (visible_items - 1) as f32 * (TEMPLATE_CIRCLE_ITEM_WIDTH + gap)
                + TEMPLATE_CIRCLE_RING_RIGHT;
            let next_circle_left = MOBILE_TEMPLATE_RAIL_PADDING
                + visible_items as f32 * (TEMPLATE_CIRCLE_ITEM_WIDTH + gap)
                + TEMPLATE_CIRCLE_RING_LEFT;

            assert!(last_circle_right <= width - MOBILE_TEMPLATE_RIGHT_PADDING);
            assert!(next_circle_left >= width);
        }
    }

    #[test]
    fn minimum_native_width_keeps_a_usable_viewport() {
        let layout = responsive_editor_widths(640.0);
        let remaining_width =
            640.0 - layout.left_rail - layout.right_rail - layout.inspector_default;
        assert!(remaining_width >= 280.0);
        assert!(layout.inspector_default >= 208.0);
    }

    #[test]
    fn selecting_a_layer_opens_inspector_but_preserves_manual_close() {
        let mut previous = None;
        let mut selected = Some("layer-1".to_owned());
        let mut inspector_open = false;
        let mut tab = InspectorTab::Effects;

        update_inspector_selection(
            &selected,
            &mut previous,
            &mut inspector_open,
            &mut tab,
            false,
        );
        assert!(inspector_open);
        assert_eq!(tab, InspectorTab::LayerActions);

        inspector_open = false;
        update_inspector_selection(
            &selected,
            &mut previous,
            &mut inspector_open,
            &mut tab,
            false,
        );
        assert!(!inspector_open);

        selected = Some("layer-2".to_owned());
        update_inspector_selection(
            &selected,
            &mut previous,
            &mut inspector_open,
            &mut tab,
            false,
        );
        assert!(inspector_open);

        selected = None;
        update_inspector_selection(
            &selected,
            &mut previous,
            &mut inspector_open,
            &mut tab,
            false,
        );
        assert!(!inspector_open);
    }

    #[test]
    fn multi_selection_keeps_inspector_closed_after_selection_changes() {
        let mut previous = Some("layer-1".to_owned());
        let selected = Some("layer-2".to_owned());
        let mut inspector_open = true;
        let mut tab = InspectorTab::LayerActions;

        update_inspector_selection(
            &selected,
            &mut previous,
            &mut inspector_open,
            &mut tab,
            true,
        );

        assert!(!inspector_open);
        assert_eq!(previous, selected);
    }

    #[test]
    fn settings_drawer_stays_pinned_to_the_menu_side_after_resizing() {
        let context = egui::Context::default();
        let mut app = MotionApp::default();
        app.settings_open = true;
        for (width, height) in [
            (1280.0, 900.0),
            (360.0, 640.0),
            (640.0, 480.0),
            (1024.0, 720.0),
        ] {
            let screen_rect =
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(width, height));
            let mut actual_rect = None;
            let mut expected_rect = None;
            let output = context.run_pass(
                egui::RawInput {
                    screen_rect: Some(screen_rect),
                    ..Default::default()
                },
                |ctx| {
                    expected_rect = Some(ctx.content_rect());
                    actual_rect = draw_settings_drawer(ctx, &mut app, false);
                },
            );
            output.drop_without_applying_deltas();

            let actual_rect = actual_rect.expect("open settings drawer should be rendered");
            let expected_rect = expected_rect.expect("egui content rect should be available");
            let expected_width =
                (expected_rect.width() * if width < 768. { 0.8 } else { 0.92 }).min(356.0);
            assert!(
                (if width < 768. {
                    actual_rect.left() - expected_rect.left()
                } else {
                    actual_rect.right() - expected_rect.right()
                })
                .abs()
                    < 0.5,
                "viewport {width}x{height}, drawer rect {actual_rect:?}",
            );
            assert!((actual_rect.width() - expected_width).abs() < 0.5);
            assert!((actual_rect.height() - expected_rect.height()).abs() < 0.5);
        }
    }

    #[test]
    fn settings_drawer_closes_on_escape_and_backdrop_click() {
        let context = egui::Context::default();
        let mut app = MotionApp::default();
        app.settings_open = true;
        let screen_rect =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(900.0, 700.0));

        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ctx| {
                let _ = draw_settings_drawer(ctx, &mut app, false);
            },
        );
        output.drop_without_applying_deltas();
        assert!(!app.settings_open);

        app.settings_open = true;
        let context = egui::Context::default();
        let outside = egui::Pos2::new(10.0, 350.0);
        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                events: vec![
                    egui::Event::PointerMoved(outside),
                    egui::Event::PointerButton {
                        pos: outside,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: outside,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                let _ = draw_settings_drawer(ctx, &mut app, true);
            },
        );
        output.drop_without_applying_deltas();
        assert!(app.settings_open);

        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                ..Default::default()
            },
            |ctx| {
                let _ = draw_settings_drawer(ctx, &mut app, false);
            },
        );
        output.drop_without_applying_deltas();

        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                events: vec![
                    egui::Event::PointerMoved(outside),
                    egui::Event::PointerButton {
                        pos: outside,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                let _ = draw_settings_drawer(ctx, &mut app, false);
            },
        );
        output.drop_without_applying_deltas();

        let mut pointer_clicked = false;
        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                events: vec![egui::Event::PointerButton {
                    pos: outside,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ctx| {
                pointer_clicked = ctx.input(|input| input.pointer.primary_clicked());
                let _ = draw_settings_drawer(ctx, &mut app, false);
            },
        );
        output.drop_without_applying_deltas();
        assert!(pointer_clicked);
        assert!(!app.settings_open);
    }
}

#[cfg(test)]
mod editor_checks {

    use super::*;
    use crate::state::{AddSubTab, BorderShadowTab, FillMode, LayerKind, TransformSubTab};
    use exoalight_shared::project::FrameRate;

    fn phone_gesture(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        start: egui::Pos2,
        end: egui::Pos2,
    ) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render_size(
            ctx,
            app,
            size,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        if start != end {
            for i in 1..=4 {
                render_size(
                    ctx,
                    app,
                    size,
                    vec![egui::Event::PointerMoved(start.lerp(end, i as f32 / 4.))],
                );
            }
        }
        render_size(ctx, app, size, vec![button(end, false)]);
        render_size(ctx, app, size, vec![]);
    }

    fn phone_label(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        target: &str,
    ) -> egui::Pos2 {
        let labels = render_size(ctx, app, size, vec![]);
        labels
            .iter()
            .find(|(s, _)| s == target)
            .unwrap_or_else(|| panic!("Missing {target} in {labels:?}"))
            .1
            .center()
    }

    #[test]
    fn android_safe_area_keeps_navigation_and_editor_controls_accessible() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for (size, px) in [
            (egui::vec2(360., 806.), [0, 84, 0, 96]),
            (egui::vec2(360., 806.), [0, 84, 0, 36]),
            (egui::vec2(806., 360.), [76, 24, 96, 16]),
        ] {
            let safe = egui::Rect::from_min_max(
                egui::pos2(px[0] as f32 / 2., px[1] as f32 / 2.),
                egui::pos2(size.x - px[2] as f32 / 2., size.y - px[3] as f32 / 2.),
            );
            for editing in [false, true] {
                let mut app = if editing {
                    editor()
                } else {
                    MotionApp::default()
                };
                for pass in 0..3 {
                    let mut raw = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    raw.viewports
                        .entry(egui::ViewportId::ROOT)
                        .or_default()
                        .native_pixels_per_point = Some(2.);
                    apply_safe_area(&mut raw, px, 1.);
                    let out = ctx.run_ui(raw, |ui| {
                        assert_eq!(ctx.content_rect(), safe);
                        let ui = &mut android_content(ui);
                        assert_eq!(ui.max_rect(), safe);
                        if editing {
                            app.editor_ui(ui, &ctx, 0.016)
                        } else {
                            app.home_ui(ui, &ctx)
                        }
                    });
                    if pass == 2 && size.x < 600. {
                        let mut found = 0;
                        for shape in &out.shapes {
                            if let egui::Shape::Text(t) = &shape.shape {
                                let label = t.galley.text();
                                if (editing && label == "Effects")
                                    || (!editing && matches!(label, "ExoAlight" | "Home" | "MCP"))
                                {
                                    let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                                    assert!(
                                        safe.expand(1.).contains_rect(rect),
                                        "{label} {rect:?} outside {safe:?}"
                                    );
                                    found += 1;
                                }
                            }
                        }
                        assert!(found >= if editing { 1 } else { 3 }, "Missing labels");
                    }
                    out.drop_without_applying_deltas();
                }
            }
        }
    }

    #[test]
    fn mcp_header_buttons_accept_taps_in_home_and_editor() {
        for size in [
            egui::vec2(258., 574.),
            egui::vec2(360., 806.),
            egui::vec2(768., 1024.),
            egui::vec2(1280., 800.),
        ] {
            for editing in [false, true] {
                let ctx = egui::Context::default();
                theme::apply(&ctx);
                let mut app = if editing {
                    editor()
                } else {
                    MotionApp::default()
                };
                if let Some(state) = &mut app.editor {
                    state.select_layer(None);
                    state.inspector_open = false;
                }
                let mut pos = egui::Pos2::ZERO;
                for pass in 0..5 {
                    let mut raw = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    if size.x < 600. {
                        raw.viewports
                            .entry(egui::ViewportId::ROOT)
                            .or_default()
                            .native_pixels_per_point = Some(2.);
                        apply_safe_area(&mut raw, [0, 84, 0, 96], 1.);
                    }
                    if pass >= 3 {
                        raw.events = vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed: pass == 3,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ];
                    }
                    let out = ctx.run_ui(raw, |ui| {
                        let ui = &mut android_content(ui);
                        if editing {
                            app.editor_ui(ui, &ctx, 0.016)
                        } else {
                            app.home_ui(ui, &ctx)
                        }
                    });
                    if pass == 2 {
                        pos = out
                            .shapes
                            .iter()
                            .find_map(|shape| match &shape.shape {
                                egui::Shape::Text(t) if t.galley.text() == "MCP" => {
                                    Some(egui::Rect::from_min_size(t.pos, t.galley.size()).center())
                                }
                                _ => None,
                            })
                            .unwrap_or_default();
                    }
                    out.drop_without_applying_deltas();
                }
                assert!(
                    app.connections.open,
                    "{size:?} editing {editing} tap {pos:?}"
                );
            }
        }
    }

    #[test]
    fn native_home_and_editor_follow_resizes_and_display_scale() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let mut home = MotionApp::default();
        for (w, h, dpr) in [
            (1280., 800., 1.25),
            (412., 924., 2.625),
            (258., 574., 2.),
            (360., 716., 3.),
            (412., 924., 2.625),
        ] {
            let size = Vec2::new(w, h);
            let input = || {
                let mut raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                raw.viewports
                    .entry(egui::ViewportId::ROOT)
                    .or_default()
                    .native_pixels_per_point = Some(dpr);
                raw
            };
            for editor_open in [false, true] {
                for _ in 0..2 {
                    let out = ctx.run_ui(input(), |ui| {
                        if editor_open {
                            app.editor_ui(ui, &ctx, 0.016)
                        } else {
                            home.home_ui(ui, &ctx)
                        }
                    });
                    out.drop_without_applying_deltas();
                }
                let out = ctx.run_ui(input(), |ui| {
                    if editor_open {
                        app.editor_ui(ui, &ctx, 0.016)
                    } else {
                        home.home_ui(ui, &ctx)
                    }
                });
                if w < 600. {
                    let labels: Vec<_> = out
                        .shapes
                        .iter()
                        .filter_map(|s| {
                            if let egui::Shape::Text(t) = &s.shape {
                                Some((
                                    t.galley.text(),
                                    egui::Rect::from_min_size(t.pos, t.galley.size()),
                                ))
                            } else {
                                None
                            }
                        })
                        .collect();
                    let bounds = |label: &str| {
                        labels
                            .iter()
                            .find(|(n, _)| *n == label)
                            .unwrap_or_else(|| panic!("missing {label} at {size:?}"))
                            .1
                    };
                    if editor_open {
                        assert!((bounds("00:00:00").center().x - w / 2.).abs() < 2.);
                        assert!(bounds("Effects").right() <= w);
                    } else {
                        let mut right = 0.;
                        for label in ["Home", "Tutorials", "+", "Templates", "Projects"] {
                            let r = labels
                                .iter()
                                .find(|(s, b)| *s == label && b.center().y > h - 68.)
                                .unwrap_or_else(|| panic!("missing nav {label} at {size:?}"))
                                .1;
                            assert!(
                                r.left() >= right && r.right() <= w && r.bottom() <= h,
                                "{label} {r:?} at {size:?}"
                            );
                            right = r.right();
                        }
                        for title in ["“Where do I start?”", "Getting started  ·  8 steps"] {
                            let r = bounds(title);
                            assert!(
                                labels
                                    .iter()
                                    .filter(|(n, _)| *n == "View all ›")
                                    .all(|(_, b)| !r.intersects(*b)),
                                "{title} at {size:?}"
                            );
                        }
                    }
                }
                out.drop_without_applying_deltas();
            }
        }
    }

    fn hold_phone_layer(ctx: &egui::Context, app: &mut MotionApp, size: Vec2, start: egui::Pos2) {
        render_size(
            ctx,
            app,
            size,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                time: Some(ctx.input(|i| i.time) + 0.43),
                ..Default::default()
            },
            |ui| app.editor_ui(ui, ctx, 0.016),
        );
        output.drop_without_applying_deltas();
    }

    #[test]
    fn layer_gestures_remain_distinct_across_native_layouts() {
        for (w, h) in [(360., 800.), (768., 1024.), (1280., 800.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let size = Vec2::new(w, h);
            let mut app = editor();
            let st = app.editor.as_mut().unwrap();
            st.select_layer(None);
            let first = st.layers[0].id.clone();
            let history = st.undo_stack.len();
            for _ in 0..4 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let row = |app: &mut MotionApp, label: &str| {
                render_size(&ctx, app, size, vec![])
                    .into_iter()
                    .filter(|(text, _)| text == label)
                    .map(|(_, rect)| rect.center().y)
                    .max_by(f32::total_cmp)
                    .unwrap()
            };
            let release = |pos| {
                vec![
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerGone,
                ]
            };
            let first_y = row(&mut app, "Rectangle 1");
            let second_y = row(&mut app, "Circle 1");
            let gap = egui::pos2(w * 0.36, first_y);
            let drop = egui::pos2(gap.x, second_y);
            hold_phone_layer(&ctx, &mut app, size, gap);
            render_size(&ctx, &mut app, size, vec![egui::Event::PointerMoved(drop)]);
            assert!(
                (row(&mut app, "Rectangle 1") - second_y).abs() < 2.,
                "{size:?}"
            );
            render_size(&ctx, &mut app, size, release(drop));
            let st = app.editor.as_ref().unwrap();
            assert_eq!(st.layers[1].id, first);
            assert!(!st.inspector_open && st.selected_layer.is_none());
            let scrub = egui::pos2(w * 0.56, second_y + 26.);
            phone_gesture(&ctx, &mut app, size, scrub, scrub - egui::Vec2::X * 52.);
            let time = app.editor.as_ref().unwrap().playhead_sec;
            assert!(time > 0., "{size:?}");
            let thumb = egui::pos2(if w > 1000. { 96. } else { 44. }, first_y);
            hold_phone_layer(&ctx, &mut app, size, thumb);
            let end = egui::pos2(thumb.x, second_y);
            render_size(&ctx, &mut app, size, vec![egui::Event::PointerMoved(end)]);
            render_size(&ctx, &mut app, size, release(end));
            render_size(&ctx, &mut app, size, vec![]);
            let st = app.editor.as_ref().unwrap();
            assert!(st.is_multi() && !st.inspector_open, "{size:?}, {thumb:?}");
            assert_eq!(st.selected_ids.len(), 2, "{size:?}");
            assert!(st.layers.iter().all(|l| l.visible && l.start_sec == 0.));
            assert_eq!(st.playhead_sec, time);
            assert_eq!(st.undo_stack.len(), history + 1);
        }
    }

    #[test]
    fn phone_layer_hold_expands_focused_tracks_and_reorders_both_ways() {
        for (w, h, from, x) in [(258., 574., 0, 90.), (360., 716., 1, 90.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            let size = Vec2::new(w, h);
            let st = app.editor.as_mut().unwrap();
            let id = st.layers[from].id.clone();
            let name = st.layers[from].name.clone();
            let other = st.layers[1 - from].name.clone();
            st.select_layer(Some(id.clone()));
            let history = st.undo_stack.len();
            for _ in 0..4 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let track = |app: &mut MotionApp, label: &str| {
                render_size(&ctx, app, size, vec![])
                    .into_iter()
                    .find(|(text, b)| text == label && b.center().y > size.y * 0.4)
                    .unwrap_or_else(|| panic!("Missing track {label} at {size:?}"))
                    .1
                    .center()
            };
            let y = track(&mut app, &name).y;
            let start = egui::pos2(x, y);
            hold_phone_layer(&ctx, &mut app, size, start);
            assert_eq!(
                app.editor.as_ref().unwrap().timeline_reorder_drag.as_ref(),
                Some(&id)
            );
            let expanded = track(&mut app, &name);
            assert!((expanded.y - y).abs() < 2.);
            let end = egui::pos2(x, track(&mut app, &other).y);
            render_size(&ctx, &mut app, size, vec![egui::Event::PointerMoved(end)]);
            assert_eq!(
                app.editor.as_ref().unwrap().timeline_reorder_target,
                Some(1 - from)
            );
            render_size(
                &ctx,
                &mut app,
                size,
                vec![
                    egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerGone,
                ],
            );
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let restored = track(&mut app, &name);
            assert!((restored.y - y).abs() < 2.);
            let st = app.editor.as_mut().unwrap();
            assert_eq!(st.layers[1 - from].id, id);
            assert!(st.layers[1 - from].visible && st.inspector_open);
            assert_eq!(st.undo_stack.len(), history + 1);
            st.sync_project().unwrap();
            let reopened = EditorState::new(st.project.clone(), None);
            assert_eq!(reopened.layers[1 - from].id, id);
            st.undo();
            assert_eq!(st.layers[from].id, id);
        }
    }

    #[test]
    fn project_title_focus_keeps_layer_badge_clear_on_tablet_and_desktop() {
        for size in [
            Vec2::new(1024., 768.),
            Vec2::new(1280., 800.),
            Vec2::new(1920., 920.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            app.project_name = "New Project 1".into();
            app.editor.as_mut().unwrap().layers[0].name = "Pointer 1".into();
            let header = |app: &mut MotionApp, label: &str| {
                let text = render_size(&ctx, app, size, vec![]);
                text.iter()
                    .find(|(s, r)| s == label && r.center().y < 60.)
                    .unwrap_or_else(|| panic!("Missing {label} at {size:?}"))
                    .1
            };
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let before = header(&mut app, "Pointer 1");
            let title = header(&mut app, "New Project 1");
            phone_gesture(&ctx, &mut app, size, title.center(), title.center());
            assert!(ctx.egui_wants_keyboard_input());
            let focused = header(&mut app, "Pointer 1");
            assert!(
                (before.left() - focused.left()).abs() < 1.,
                "{size:?}: {before:?} vs {focused:?}"
            );
            let clear = egui::pos2(title.left() + 245. - 16., title.center().y);
            phone_gesture(&ctx, &mut app, size, clear, clear);
            assert!(app.project_name.is_empty());
            render_size(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::Text("Long project name ".repeat(6))],
            );
            assert!(app.project_name.starts_with("Long project name"));
            assert!((before.left() - header(&mut app, "Pointer 1").left()).abs() < 1.);
        }
    }

    #[test]
    fn timing_timestamp_marks_displayed_frame_without_menu_or_seek() {
        for size in [
            Vec2::new(360., 716.),
            Vec2::new(768., 1024.),
            Vec2::new(1280., 800.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            let s = app.editor.as_mut().unwrap();
            let frame = 13 * 60 + 26;
            s.seek_frame(frame);
            let selection = s.selected_layer.clone();
            let history = s.undo_stack.len();
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let badge = render_size(&ctx, &mut app, size, vec![])
                .into_iter()
                .filter(|(text, _)| text == "00:13:26")
                .max_by(|a, b| a.1.center().y.total_cmp(&b.1.center().y))
                .unwrap()
                .1
                .center();
            for pos in [badge + Vec2::X * 18., badge] {
                phone_gesture(&ctx, &mut app, size, pos, pos);
                let s = app.editor.as_ref().unwrap();
                assert!(!egui::Popup::is_any_open(&ctx));
                assert_eq!(s.timecode(), "00:13:26");
                assert_eq!(s.markers, vec![frame as f32 / 60.]);
                assert_eq!(s.selected_layer, selection);
                assert_eq!(s.undo_stack.len(), history + 1);
            }
            phone_gesture(&ctx, &mut app, size, badge, badge + Vec2::X * 48.);
            let s = app.editor.as_mut().unwrap();
            assert!(s.frame(s.playhead_sec) < frame);
            assert_eq!(s.markers.len(), 1);
            s.undo();
            assert!(s.markers.is_empty());
            s.redo();
            s.sync_project().unwrap();
            let reopened = EditorState::new(s.project.clone(), None);
            assert_eq!(reopened.markers, s.markers);
        }
    }

    #[test]
    fn timing_phone_caps_and_center_survive_forward_and_backward_scrub() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(360., 716.);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.layers[0].end_sec = 1.5;
        s.tab = InspectorTab::LayerActions;
        let id = s.layers[0].id.clone();
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        for (cap, delta) in [("›", 50.), ("‹", 50.)] {
            let from = phone_label(&ctx, &mut app, size, cap);
            phone_gesture(&ctx, &mut app, size, from, from + Vec2::X * delta);
        }
        let s = app.editor.as_ref().unwrap();
        assert_eq!((s.layers[0].start_sec, s.layers[0].end_sec), (0.5, 2.));
        for (from, to, code) in [(300., 50., "00:02:30"), (50., 200., "00:01:00")] {
            let time = app.editor.as_ref().unwrap().timecode();
            let y = phone_label(&ctx, &mut app, size, &time).y;
            phone_gesture(&ctx, &mut app, size, egui::pos2(from, y), egui::pos2(to, y));
            assert!((phone_label(&ctx, &mut app, size, code).x - 180.).abs() < 1.);
            assert_eq!(
                app.editor.as_ref().unwrap().selected_layer.as_ref(),
                Some(&id)
            );
        }
    }

    #[test]
    fn phone_layer_full_length_clip_moves_with_keys_and_undo_restores_duration() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(360., 716.);
        let mut app = editor();
        let st = app.editor.as_mut().unwrap();
        st.add_layer(LayerKind::Shape, "Circle", "Circle", Color32::WHITE);
        let name = st.layers[0].name.clone();
        let duration = st.duration_sec;
        assert_eq!(st.layers[0].end_sec, duration);
        crate::inspector::keyframe(st);
        st.tab = InspectorTab::LayerActions;
        let history = st.undo_stack.len();
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let y = render_size(&ctx, &mut app, size, vec![])
            .into_iter()
            .find(|(s, b)| s == &name && b.center().y > 300.)
            .unwrap()
            .1
            .center()
            .y;
        let start = egui::pos2(220., y);
        phone_gesture(&ctx, &mut app, size, start, start + Vec2::X * 100.);
        let st = app.editor.as_mut().unwrap();
        assert_eq!(st.undo_stack.len(), history + 1);
        assert_eq!(st.layers[0].start_sec, 1.);
        assert_eq!(st.layers[0].end_sec, duration + 1.);
        assert_eq!(st.layers[0].transform_keyframes[0].time_sec, 1.);
        assert_eq!(st.duration_sec, duration + 1.);
        st.sync_project().unwrap();
        let reopened = EditorState::new(st.project.clone(), None);
        assert_eq!(reopened.duration_sec, duration + 1.);
        assert_eq!(reopened.layers[0].start_sec, 1.);
        st.undo();
        assert_eq!(st.layers[0].start_sec, 0.);
        assert_eq!(st.duration_sec, duration);
        st.redo();
        assert_eq!(st.duration_sec, duration + 1.);
    }

    #[test]
    fn phone_layer_actions_open_only_from_transport() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(258., 574.);
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let top = egui::pos2(236., 21.);
        phone_gesture(&ctx, &mut app, size, top, top);
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(!labels.iter().any(|(s, _)| s == "Select All Layers"));
        assert!(labels.iter().any(|(s, _)| s == "+ New Null parent"));
        let away = egui::pos2(20., 90.);
        phone_gesture(&ctx, &mut app, size, away, away);
        let ruler = phone_label(&ctx, &mut app, size, "00:00:00");
        let menu = egui::pos2(203., ruler.y - 41.);
        phone_gesture(&ctx, &mut app, size, menu, menu);
        let duplicate = phone_label(&ctx, &mut app, size, "Duplicate 1 Layer");
        assert!(duplicate.y > menu.y);
        let last = phone_label(&ctx, &mut app, size, "Deselect Layer");
        assert!(last.y < size.y - 6.);
        phone_gesture(&ctx, &mut app, size, duplicate, duplicate);
        assert_eq!(app.editor.as_ref().unwrap().layers.len(), 3);
    }

    #[test]
    fn phone_text_entry_and_font_changes_survive_reopen() {
        for (w, h) in [(258., 574.), (360., 716.), (360., 430.)] {
            let size = Vec2::new(w, h);
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            app.editor.as_mut().unwrap().tab = InspectorTab::Add;
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let tap_label = |app: &mut MotionApp, label: &str| {
                let pos = phone_label(&ctx, app, size, label);
                phone_gesture(&ctx, app, size, pos, pos);
            };
            tap_label(&mut app, "Text");
            assert!(crate::text_tool::editing(app.editor.as_ref().unwrap()));
            render_size(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::Text("hello".into())],
            );
            let layer = &app.editor.as_ref().unwrap().layers[0];
            assert_eq!(layer.text, "hello");
            assert_eq!(layer.name, "hello");
            let initial = layer.scale;
            let height = h - 42.;
            let pos = egui::pos2(
                w * (0.5 + initial[0] * 0.5),
                42. + (height - (height * 0.14).clamp(56., 72.)) * 0.5,
            );
            phone_gesture(&ctx, &mut app, size, pos, pos + Vec2::X * 25.);
            let layer = &app.editor.as_ref().unwrap().layers[0];
            assert!(layer.scale[0] > initial[0], "{w}");
            assert_eq!(layer.scale[1], initial[1]);
            tap_label(&mut app, "Inter Regular");
            if h < 450. {
                tap_label(&mut app, "Search fonts");
                render_size(
                    &ctx,
                    &mut app,
                    size,
                    vec![egui::Event::Text("inter bold".into())],
                );
            }
            tap_label(&mut app, "Inter Bold Italic");
            let layer = &app.editor.as_ref().unwrap().layers[0];
            assert_eq!(layer.text_style.face, crate::text_tool::Face::Bold);
            assert!(layer.text_style.italic);
            tap_label(&mut app, "18pt");
            let slider = egui::pos2(w * 0.7, 64.);
            phone_gesture(&ctx, &mut app, size, slider, slider);
            assert!(app.editor.as_ref().unwrap().layers[0].scale[1] > initial[1]);
            let color = egui::pos2(w - if w == 258. { 51. } else { 62. }, 21.);
            phone_gesture(&ctx, &mut app, size, color, color);
            let red = egui::pos2(if w == 258. { 35. } else { 104. }, 88.);
            phone_gesture(&ctx, &mut app, size, red, red);
            assert_eq!(
                app.editor.as_ref().unwrap().layers[0].color,
                [255, 68, 68, 255]
            );
            let done = egui::pos2(w - 22., 21.);
            phone_gesture(&ctx, &mut app, size, done, done);
            let st = app.editor.as_mut().unwrap();
            assert_eq!(st.tab, InspectorTab::LayerActions);
            st.sync_project().unwrap();
            let reopened = EditorState::new(st.project.clone(), None);
            assert_eq!(reopened.layers[0].text, "hello");
            assert_eq!(reopened.layers[0].text_style, st.layers[0].text_style);
            let svg = crate::viewport::export_svg(&reopened).unwrap();
            assert!(svg.contains(r#"font-weight="700" font-style="italic""#));
        }
    }

    #[test]
    fn vector_pad_canvas_drag_and_contours_on_phone_and_tablet() {
        for (w, h) in [(258., 574.), (360., 716.), (1024., 768.)] {
            let size = Vec2::new(w, h);
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            let st = app.editor.as_mut().unwrap();
            st.tab = InspectorTab::Add;
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let label = if w == 360. {
                "Vector\nDrawing"
            } else {
                "Vector"
            };
            let pos = phone_label(&ctx, &mut app, size, label);
            phone_gesture(&ctx, &mut app, size, pos, pos);
            let st = app.editor.as_ref().unwrap();
            assert!(crate::vector::editing(st), "{size:?}");
            let pad = phone_label(
                &ctx,
                &mut app,
                size,
                if w == 360. {
                    "Swipe here to position next\npoint, then tap here to place it"
                } else {
                    "Swipe to position\nTap to place a point"
                },
            );
            phone_gesture(&ctx, &mut app, size, pad, pad);
            phone_gesture(&ctx, &mut app, size, pad, pad + Vec2::new(46., -24.));
            phone_gesture(&ctx, &mut app, size, pad, pad);
            let st = app.editor.as_ref().unwrap();
            assert_eq!(
                st.layers[0].vector.as_ref().unwrap().contours[0]
                    .points
                    .len(),
                2
            );
            let start = egui::pos2(
                if w > 600. { 380. } else { w / 2. },
                if w > 600. {
                    236.
                } else if w == 360. {
                    216.
                } else {
                    179.
                },
            );
            let bottom = start + Vec2::new(-34., 37.);
            phone_gesture(&ctx, &mut app, size, bottom, bottom);
            let st = app.editor.as_ref().unwrap();
            let before = st.layers[0].vector.as_ref().unwrap().contours.clone();
            assert_eq!(before[0].points.len(), 3);
            let n = st.undo_stack.len();
            phone_gesture(&ctx, &mut app, size, bottom, bottom + Vec2::new(18., -26.));
            let st = app.editor.as_mut().unwrap();
            assert_eq!(st.undo_stack.len(), n + 1);
            assert_ne!(st.layers[0].vector.as_ref().unwrap().contours, before);
            st.undo();
            assert_eq!(st.layers[0].vector.as_ref().unwrap().contours, before);
            let add = egui::pos2(if w > 600. { 948. } else { w - 26. }, 21.);
            phone_gesture(&ctx, &mut app, size, add, add);
            let st = app.editor.as_ref().unwrap();
            assert_eq!(
                st.layers[0].vector.as_ref().unwrap().contours.len(),
                2,
                "{size:?}"
            );
        }
    }

    #[test]
    fn narrow_phone_can_tap_last_lighten_option_and_box_blur_key() {
        let size = Vec2::new(258., 574.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render_size(&ctx, &mut app, size, vec![]);
        let st = app.editor.as_mut().unwrap();
        st.tab = InspectorTab::Blending;
        st.blending_open_group = Some("Lighten".into());
        let pos = phone_label(&ctx, &mut app, size, "Linear Dodge");
        assert!(pos.y < size.y - 8.);
        phone_gesture(&ctx, &mut app, size, pos, pos);
        let st = app.editor.as_mut().unwrap();
        assert_eq!(st.layers[0].blend_mode, state::BlendMode::LinearDodge);
        assert!(inspector::add_catalog_effect(st, "boxblur"));
        st.tab = InspectorTab::Effects;
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert_eq!(
            labels.iter().filter(|(text, _)| text == "Strength").count(),
            1
        );
        assert!(!labels
            .iter()
            .any(|(text, _)| matches!(text.as_str(), "Iterations" | "Scale" | "Style")));
        let pos = egui::pos2(21., 475.);
        phone_gesture(&ctx, &mut app, size, pos, pos);
        let st = app.editor.as_ref().unwrap();
        assert_eq!(st.layers[0].effects[0].keyframes["strength"][0].frame, 0);
    }

    #[test]
    fn phone_shape_pages_swipe_then_insert_at_the_playhead() {
        let size = Vec2::new(360., 716.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.seek(1.);
        state.tab = InspectorTab::Add;
        state.add_tab = AddSubTab::Shape;
        for _ in 0..2 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        phone_gesture(
            &ctx,
            &mut app,
            size,
            egui::pos2(236., 557.),
            egui::pos2(80., 557.),
        );
        let pos = egui::pos2(92., 664.);
        phone_gesture(&ctx, &mut app, size, pos, pos);
        let st = app.editor.as_mut().unwrap();
        assert_eq!(st.layers[0].shape, "Heart");
        assert_eq!(st.layers[0].start_sec, 1.);
        assert_eq!(st.tab, InspectorTab::LayerActions);
        st.undo();
        assert_eq!(st.layers.len(), 2);
    }

    #[test]
    fn phone_color_key_and_opacity_reopen_independently() {
        let size = Vec2::new(258., 574.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render_size(&ctx, &mut app, size, vec![]);
        for tab in [InspectorTab::ColorFill, InspectorTab::Blending] {
            let state = app.editor.as_mut().unwrap();
            state.tab = tab;
            state.seek(0.);
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let pos = egui::pos2(20., 476.);
            phone_gesture(&ctx, &mut app, size, pos, pos);
            let state = app.editor.as_mut().unwrap();
            state.seek(1.);
            if tab == InspectorTab::ColorFill {
                state.layers[0].color = [176, 91, 44, 255];
            } else {
                state.layers[0].opacity = 0.4;
            }
            phone_gesture(&ctx, &mut app, size, pos, pos);
        }
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.layers[0].color_keyframes.len(), 2);
        assert_eq!(state.layers[0].opacity_keyframes.len(), 2);
        state.sync_project().unwrap();
        let mut reopened = EditorState::new(state.project.clone(), None);
        reopened.seek(0.5);
        assert_eq!(reopened.layers[0].color, [126, 100, 100, 255]);
        assert!((reopened.layers[0].opacity - 0.7).abs() < 0.001);
    }

    #[test]
    fn phone_multi_key_drag_duplicate_delete_and_reopen() {
        use crate::animation::Curve;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(258., 580.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        for t in [0., 1., 2.] {
            state.seek(t);
            state.layers[0].rotation = t * 20.;
            inspector::keyframe(state);
        }
        state.layers[0].transform_keyframes[0].curve = Some(Curve::Hold);
        let history = state.undo_stack.len();
        state.seek(0.);
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let more = egui::pos2(28., 552.);
        phone_gesture(&ctx, &mut app, size, more, more);
        tap(&mut app, "0f");
        tap(&mut app, "60f");
        let shift = phone_label(&ctx, &mut app, size, "Drag to shift");
        phone_gesture(&ctx, &mut app, size, shift, shift + Vec2::X * 30.);
        let frames = |app: &MotionApp| {
            app.editor.as_ref().unwrap().layers[0]
                .transform_keyframes
                .iter()
                .map(|k| (k.time_sec * 60.).round() as i64)
                .collect::<Vec<_>>()
        };
        assert_eq!(frames(&app), [5, 65, 120]);
        assert_eq!(app.editor.as_ref().unwrap().undo_stack.len(), history + 1);
        let row = phone_label(&ctx, &mut app, size, "Rectangle 1");
        let at = egui::pos2(133., row.y);
        phone_gesture(&ctx, &mut app, size, at, at + Vec2::X * (size.x / 3.6 / 2.));
        assert_eq!(frames(&app), [35, 95, 120]);
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.layers[0].start_sec, 0.);
        assert_eq!(state.undo_stack.len(), history + 2);
        state.seek(3.);
        tap(&mut app, "Duplicate here");
        assert_eq!(frames(&app), [35, 95, 120, 180, 240]);
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.undo_stack.len(), history + 3);
        let keys = &state.layers[0].transform_keyframes;
        assert_eq!(keys[3].curve, Some(Curve::Hold));
        assert_eq!(keys[4].rotation, 20.);
        state.sync_project().unwrap();
        let mut reopened = EditorState::new(
            serde_json::from_slice(&serde_json::to_vec(&state.project).unwrap()).unwrap(),
            None,
        );
        reopened.seek(3.75);
        assert_eq!(reopened.layers[0].rotation, 0.);
        reopened.seek(4.);
        assert_eq!(reopened.layers[0].rotation, 20.);
        tap(&mut app, "Delete");
        assert_eq!(frames(&app), [35, 95, 120]);
        app.editor.as_mut().unwrap().undo();
        assert_eq!(frames(&app), [35, 95, 120, 180, 240]);
        app.editor.as_mut().unwrap().undo();
        assert_eq!(frames(&app), [35, 95, 120]);
        app.editor.as_mut().unwrap().redo();
        assert_eq!(frames(&app), [35, 95, 120, 180, 240]);
    }

    #[test]
    fn key_moves_reject_collisions_and_clip_overflow_without_partial_edits() {
        use crate::{animation::Channel, key_editor::Edit};
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        for (channel, time) in [
            (Channel::X, 0.),
            (Channel::Y, 1.),
            (Channel::X, 1.),
            (Channel::X, 3.),
        ] {
            s.transform_channel = channel;
            s.seek(time);
            inspector::keyframe(s);
        }
        s.key_selection = Some(Default::default());
        s.pick_key(0.);
        s.pick_key(1.);
        let before = s.layers[0].transform_keyframes.clone();
        let history = s.undo_stack.len();
        s.dirty = false;
        for action in [
            Edit::Shift(-1),
            Edit::Shift(120),
            Edit::Shift(661),
            Edit::Duplicate,
        ] {
            s.edit_keys(action);
            assert_eq!(s.layers[0].transform_keyframes, before);
            assert_eq!(s.undo_stack.len(), history);
            assert!(!s.dirty);
        }
        s.edit_keys(Edit::Shift(60));
        assert_eq!(s.undo_stack.len(), history + 1);
        let keys = &s.layers[0].transform_keyframes;
        assert_eq!(
            keys.iter().map(|k| k.time_sec).collect::<Vec<_>>(),
            [1., 1., 2., 3.]
        );
        assert!(keys.contains(&before[1]));
        s.undo();
        assert_eq!(s.layers[0].transform_keyframes, before);
    }

    #[test]
    fn legacy_subframe_keys_snap_only_when_moved_and_respect_trimmed_bounds() {
        use crate::key_editor::Edit;
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        for t in [1., 2.] {
            state.seek(t);
            inspector::keyframe(state);
        }
        let layer = &mut state.layers[0];
        layer.start_sec = 0.004;
        layer.end_sec = 2.996;
        layer.transform_keyframes[0].time_sec = 1.002;
        layer.transform_keyframes[1].time_sec = 2.005;
        let before = layer.transform_keyframes.clone();
        state.key_selection = Some(Default::default());
        state.pick_key(1.002);
        for delta in [-60, 60, 120] {
            state.edit_keys(Edit::Shift(delta));
            assert_eq!(state.layers[0].transform_keyframes, before);
        }
        state.edit_keys(Edit::Shift(1));
        let moved = &state.layers[0].transform_keyframes;
        assert_eq!(moved[0].time_sec, 61. / 60.);
        assert_eq!(moved[1], before[1]);
        state.undo();
        assert_eq!(state.layers[0].transform_keyframes, before);
    }

    #[test]
    fn phone_parameter_jumps_follow_clip_start_without_changing_history() {
        use exoalight_shared::project::{Interpolation, Keyframe};
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(320., 640.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        assert!(inspector::add_catalog_effect(state, "scaleassist"));
        state.tab = InspectorTab::Effects;
        let start = 2.125;
        state.layers[0].start_sec = start;
        let keys = [0, 30, 60]
            .into_iter()
            .map(|frame| Keyframe {
                frame,
                value: (1. + frame as f32 / 100.).into(),
                interpolation: Interpolation::Linear,
            })
            .collect();
        state.layers[0].effects[0]
            .keyframes
            .insert("scale".into(), keys);
        state.seek(0.);
        state.dirty = false;
        let history = state.undo_stack.len();
        for (label, at) in [
            ("0f ›", 0.),
            ("30f ›", 0.5),
            ("60f ›", 1.),
            ("‹ 30f", 0.5),
            ("‹ 0f", 0.),
        ] {
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let pos = phone_label(&ctx, &mut app, size, label);
            phone_gesture(&ctx, &mut app, size, pos, pos);
            let state = app.editor.as_ref().unwrap();
            assert_eq!(state.playhead_sec, start + at);
            assert_eq!(state.undo_stack.len(), history);
            assert!(!state.dirty);
        }
    }

    #[test]
    fn phone_curve_clipboard_transfers_only_outgoing_timing() {
        use crate::animation::{Channel, Curve};
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 740.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        for channel in [Channel::All, Channel::Rotation] {
            state.transform_channel = channel;
            for time in [0., 1., 2.] {
                state.seek(time);
                state.layers[0].rotation = 40. * time;
                inspector::keyframe(state);
            }
        }
        let curve = Curve::Cubic([0.3, 0., 0.4, 1.]);
        state.layers[0].transform_keyframes[0].curve = Some(curve);
        state.transform_channel = Channel::All;
        state.transform_curve_open = true;
        state.seek(0.3);
        let history = state.undo_stack.len();
        let mut expected = state.layers[0].transform_keyframes.clone();
        let action = |app: &mut MotionApp, label: &str| {
            for _ in 0..3 {
                render_size(&ctx, app, size, vec![]);
            }
            let menu = egui::pos2(26., 709.);
            phone_gesture(&ctx, app, size, menu, menu);
            let pos = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        action(&mut app, "Copy Curve");
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.curve_clipboard, Some(curve));
        assert_eq!(state.undo_stack.len(), history);
        state.seek(1.25);
        action(&mut app, "Paste Curve");
        expected[2].curve = Some(curve);
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.layers[0].transform_keyframes, expected);
        state.transform_channel = Channel::Rotation;
        action(&mut app, "Paste to all segments");
        let state = app.editor.as_mut().unwrap();
        let mut pasted = expected.clone();
        pasted[1].curve = Some(curve);
        pasted[3].curve = Some(curve);
        assert_eq!(state.layers[0].transform_keyframes, pasted);
        assert_eq!(state.undo_stack.len(), history + 2);
        state.sync_project().unwrap();
        let reopened = EditorState::new(state.project.clone(), None);
        assert_eq!(reopened.layers[0].transform_keyframes, pasted);
        state.undo();
        assert_eq!(state.layers[0].transform_keyframes, expected);
    }

    #[test]
    fn fx_sheet_selects_presets_without_modifying_the_layer_on_open() {
        for size in [
            Vec2::new(258., 574.),
            Vec2::new(360., 716.),
            Vec2::new(768., 1024.),
            Vec2::new(1024., 768.),
            Vec2::new(1280., 800.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            let st = app.editor.as_mut().unwrap();
            st.tab = InspectorTab::Browser;
            st.effect_browser_category = Some("color".into());
            let history = st.undo_stack.len();
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let tap = |app: &mut MotionApp, point| phone_gesture(&ctx, app, size, point, point);
            let pick = |app: &mut MotionApp, label| {
                let p = phone_label(&ctx, app, size, label);
                tap(app, p);
            };
            pick(&mut app, "Brightness / Contrast");
            let st = app.editor.as_ref().unwrap();
            assert_eq!(
                st.effect_detail.as_deref(),
                Some("brightnesscontrast"),
                "{size:?}"
            );
            assert!(st.selected().unwrap().effects.is_empty());
            pick(&mut app, "Guide");
            assert!(app.editor.as_ref().unwrap().effect_guide);
            pick(&mut app, "Presets");
            let pos = phone_label(&ctx, &mut app, size, "Brighten");
            let right = if crate::mobile::stacked(size) {
                size.x
            } else {
                size.x - 56.
            };
            tap(&mut app, egui::pos2(right - 24., pos.y));
            let st = app.editor.as_ref().unwrap();
            assert!(
                st.project
                    .metadata
                    .contains_key("exoalign.editor.favoritePresets"),
                "{size:?}"
            );
            assert_eq!(st.undo_stack.len(), history);
            pick(&mut app, "Brighten");
            let st = app.editor.as_mut().unwrap();
            assert_eq!(st.tab, InspectorTab::Effects);
            assert_eq!(
                st.selected().unwrap().effects[0].parameters["brightness"],
                0.25
            );
            assert_eq!(st.undo_stack.len(), history + 1);
            st.undo();
            assert!(st.selected().unwrap().effects.is_empty());
        }
    }

    #[test]
    fn fx_stage_swipe_rotates_pyramid_without_dragging_the_layer() {
        for size in [Vec2::new(360., 716.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            let st = app.editor.as_mut().unwrap();
            st.tab = InspectorTab::Effects;
            assert!(inspector::add_catalog_effect(st, "pyramid"));
            let pos = st.selected().unwrap().position;
            let history = st.undo_stack.len();
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let center = phone_label(&ctx, &mut app, size, "Swipe to Adjust");
            phone_gesture(&ctx, &mut app, size, center, center + Vec2::new(40., 20.));
            let st = app.editor.as_mut().unwrap();
            let layer = st.selected().unwrap();
            assert_eq!(layer.position, pos);
            let fx = &layer.effects[0];
            assert!(fx.parameters["orientY"].as_f64().unwrap() > 1.);
            assert!(fx.parameters["orientX"].as_f64().unwrap() < -1.);
            assert_eq!(st.undo_stack.len(), history + 1);
            st.undo();
            assert_eq!(
                st.selected().unwrap().effects[0].parameters["orientY"].as_f64(),
                Some(0.)
            );
        }
    }

    #[test]
    fn fx_stage_rulers_scroll_and_open_pyramid_sections() {
        for section in ["Light Source", "Texture Mapping", "Ray Marching"] {
            let size = Vec2::new(360., 716.);
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            let st = app.editor.as_mut().unwrap();
            st.tab = InspectorTab::Effects;
            assert!(inspector::add_catalog_effect(st, "pyramid"));
            let history = st.undo_stack.len();
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let from = egui::pos2(185., 590.);
            phone_gesture(&ctx, &mut app, size, from, from - Vec2::Y * 460.);
            for _ in 0..5 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let pos = phone_label(&ctx, &mut app, size, section);
            phone_gesture(&ctx, &mut app, size, pos, pos);
            for _ in 0..16 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let required = match section {
                "Light Source" => "Specularity",
                "Texture Mapping" => "Mirror",
                _ => "Precision",
            };
            let _ = phone_label(&ctx, &mut app, size, required);
            let st = app.editor.as_ref().unwrap();
            assert_eq!(st.undo_stack.len(), history);
            assert_eq!(
                st.selected().unwrap().effects[0].parameters["orientX"].as_f64(),
                Some(0.)
            );
        }
    }

    fn editor() -> MotionApp {
        let mut project = Project::new(
            "check",
            "Laptop check",
            1920,
            1080,
            FrameRate {
                numerator: 60,
                denominator: 1,
            },
        );
        project.duration_frames = 960;
        let mut state = EditorState::new(project, None);
        state.add_layer(
            LayerKind::Shape,
            "Circle",
            "Circle",
            Color32::from_rgb(140, 110, 199),
        );
        state.add_layer(
            LayerKind::Shape,
            "Rectangle",
            "Rectangle",
            Color32::from_rgb(76, 109, 156),
        );
        state.layers[0].end_sec = 12.0;
        state.layers[1].position = [0.7, 0.6];
        MotionApp {
            editor: Some(state),
            page: ProjectPage::Editor,
            project_name: "Laptop check".into(),
            ..Default::default()
        }
    }
    fn render(
        ctx: &egui::Context,
        app: &mut MotionApp,
        width: f32,
        events: Vec<egui::Event>,
    ) -> Vec<(String, egui::Rect)> {
        render_size(ctx, app, Vec2::new(width, 800.0), events)
    }
    fn render_size(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        events: Vec<egui::Event>,
    ) -> Vec<(String, egui::Rect)> {
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| app.editor_ui(ui, ctx, 0.016),
        );
        let mut labels = Vec::new();
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                let bounds = egui::Rect::from_min_size(t.pos, t.galley.size());
                if bounds.intersects(shape.clip_rect) {
                    labels.push((t.galley.text().to_owned(), bounds));
                }
            }
        }
        let meshes = ctx.tessellate(output.shapes.clone(), output.pixels_per_point);
        output.drop_without_applying_deltas();
        assert!(meshes.iter().all(|m| match &m.primitive {
            egui::epaint::Primitive::Mesh(mesh) =>
                mesh.is_valid() && mesh.vertices.iter().all(|v| v.pos.is_finite()),
            _ => true,
        }));
        labels
    }
    fn mesh_snapshot(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
    ) -> Vec<(egui::Pos2, Color32)> {
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ui| app.editor_ui(ui, ctx, 0.016),
        );
        let meshes = ctx.tessellate(output.shapes.clone(), output.pixels_per_point);
        output.drop_without_applying_deltas();
        let mut snap = Vec::new();
        for m in meshes {
            if let egui::epaint::Primitive::Mesh(mesh) = m.primitive {
                for v in mesh.vertices {
                    snap.push((v.pos, v.color));
                }
            }
        }
        snap
    }

    #[test]
    fn layer_x_y_rotation_and_effects_apply_to_live_preview() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(360., 716.);
        let mut app = editor();
        for _ in 0..3 {
            let _ = mesh_snapshot(&ctx, &mut app, size);
        }
        let st = app.editor.as_mut().unwrap();
        st.layers[0].rotation_x = 45.;
        for _ in 0..3 {
            let _ = mesh_snapshot(&ctx, &mut app, size);
        }
        let tilted = mesh_snapshot(&ctx, &mut app, size);
        let st = app.editor.as_mut().unwrap();
        st.layers[0].rotation_x = 0.;
        for _ in 0..3 {
            let _ = mesh_snapshot(&ctx, &mut app, size);
        }
        let flat = mesh_snapshot(&ctx, &mut app, size);
        let positions_of = |snap: &[(egui::Pos2, Color32)]| {
            let mut pos: Vec<egui::Pos2> = snap.iter().map(|(p, _)| *p).collect();
            pos.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
            pos
        };
        assert_ne!(
            positions_of(&tilted),
            positions_of(&flat),
            "X rotation should move live preview mesh vertices"
        );

        // An added effect must also change the live preview.
        let st = app.editor.as_mut().unwrap();
        st.select_layer(Some(st.layers[0].id.clone()));
        assert!(crate::inspector::add_catalog_effect(st, "brightnesscontrast"));
        for _ in 0..3 {
            let _ = mesh_snapshot(&ctx, &mut app, size);
        }
        let effect = mesh_snapshot(&ctx, &mut app, size);
        assert_ne!(
            effect, flat,
            "Effects should change live preview output"
        );
    }

    #[test]
    fn camera_guide_drag_moves_the_lens_and_leaves_artwork_alone() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(360., 716.);
        let mut app = editor();
        let st = app.editor.as_mut().unwrap();
        st.add_layer(LayerKind::Camera, "Camera", "Camera", Color32::WHITE);
        let history = st.undo_stack.len();
        let shape = st.layers[1].position;
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let cross = egui::pos2(180., 216.);
        phone_gesture(&ctx, &mut app, size, cross, cross + Vec2::X * 36.);
        let st = app.editor.as_ref().unwrap();
        assert!((st.layers[0].position[0] - 0.6).abs() < 0.001);
        assert_eq!(st.layers[1].position, shape);
        assert_eq!(st.undo_stack.len(), history + 1);
    }

    #[test]
    fn preview_tools_on_phone_tablet_and_desktop() {
        for (w, h) in [
            (258., 574.),
            (360., 716.),
            (768., 1024.),
            (1024., 768.),
            (1280., 800.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let size = Vec2::new(w, h);
            let mut app = editor();
            let st = app.editor.as_mut().unwrap();
            st.add_layer(LayerKind::Camera, "Camera", "Camera", Color32::WHITE);
            st.show_grid = false;
            let history = st.undo_stack.len();
            let selected = st.selected_layer.clone();
            let hint = |labels: &[(String, egui::Rect)]| {
                labels
                    .iter()
                    .any(|(t, _)| t.contains("Active Camera View."))
            };
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let stacked = crate::mobile::stacked(size);
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert_eq!(hint(&labels), stacked, "hint {size:?}");
            if !stacked {
                // Simulate rotating with the preview panel open. Only the
                // existing left desktop rail may expose zoom controls.
                app.editor.as_mut().unwrap().stage_tools = true;
                let labels = render_size(&ctx, &mut app, size, vec![]);
                let zoom: Vec<_> = labels.iter().filter(|(t, _)| t == "100%").collect();
                assert!(!zoom.is_empty() && zoom.iter().any(|(_, r)| r.center().x < 50.));
                assert!(!zoom
                    .iter()
                    .any(|(_, r)| r.center().x > w * 0.5 && r.center().x < w - 430.));
                let plus = labels
                    .iter()
                    .find(|(t, r)| t == "+" && r.center().x < 50.)
                    .unwrap()
                    .1
                    .center();
                phone_gesture(&ctx, &mut app, size, plus, plus);
                assert_eq!(
                    app.editor.as_ref().unwrap().zoom_pct,
                    110,
                    "left zoom {size:?}"
                );
                continue;
            }
            let ruler = phone_label(&ctx, &mut app, size, "00:00:00");
            let button = egui::pos2(w * 6.5 / 7., ruler.y - 45.);
            let tap = |app: &mut MotionApp, point| phone_gesture(&ctx, app, size, point, point);
            tap(&mut app, button);
            assert!(app.editor.as_ref().unwrap().stage_tools, "panel {size:?}");
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(!hint(&labels));
            let plus = labels
                .iter()
                .find(|(t, r)| t == "+" && r.center().x > w * 0.5)
                .unwrap()
                .1
                .center();
            tap(&mut app, plus);
            assert_eq!(app.editor.as_ref().unwrap().zoom_pct, 110, "zoom {size:?}");
            let icon = |index: f32| {
                egui::pos2(
                    plus.x,
                    42. + (index + 0.5) * if w == 258. { 42. } else { 61. },
                )
            };
            tap(&mut app, icon(0.));
            assert_eq!(app.editor.as_ref().unwrap().zoom_pct, 100);
            tap(&mut app, icon(1.));
            assert!(app.editor.as_ref().unwrap().show_grid, "grid {size:?}");
            tap(&mut app, icon(3.));
            assert!(app.editor.as_ref().unwrap().camera_view, "camera {size:?}");
            tap(&mut app, button);
            let st = app.editor.as_ref().unwrap();
            assert!(!st.stage_tools && st.camera_view && st.inspector_open);
            assert_eq!(st.selected_layer, selected);
            assert_eq!(st.undo_stack.len(), history);
            tap(&mut app, button);
            tap(&mut app, icon(2.));
            assert!(
                app.editor.as_ref().unwrap().is_multi(),
                "layer stack {size:?}"
            );
        }
    }

    #[test]
    fn phone_layer_actions_close_in_timeline_gaps_without_seeking() {
        for (w, h) in [(258., 578.), (412., 924.), (768., 1024.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let size = Vec2::new(w, h);
            let mut app = editor();
            let st = app.editor.as_mut().unwrap();
            let id = st.selected_layer.clone();
            let history = st.undo_stack.len();
            for right in [true, false] {
                app.editor.as_mut().unwrap().select_layer(id.clone());
                for _ in 0..3 {
                    render_size(&ctx, &mut app, size, vec![]);
                }
                let clock = phone_label(&ctx, &mut app, size, "00:00:00");
                let row = render_size(&ctx, &mut app, size, vec![])
                    .into_iter()
                    .find(|(s, r)| s == "Rectangle 1" && r.center().y > clock.y)
                    .unwrap()
                    .1
                    .center();
                let pos = if right {
                    egui::pos2(w * 0.8, clock.y - 6.)
                } else {
                    egui::pos2((w * 0.18).max(68.), row.y - 9.)
                };
                phone_gesture(&ctx, &mut app, size, pos, pos);
                let st = app.editor.as_ref().unwrap();
                assert_eq!(st.inspector_open, w > 600., "{size:?} {pos:?}");
                assert_eq!(st.undo_stack.len(), history);
                if w <= 600. {
                    assert_eq!(st.playhead_sec, 0.);
                    assert!(st.selected_layer.is_none());
                }
                app.editor.as_mut().unwrap().seek(0.);
            }
        }
    }

    #[test]
    fn phone_layer_actions_keep_ruler_drags_and_tick_taps() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(412., 924.);
        let mut app = editor();
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let clock = phone_label(&ctx, &mut app, size, "00:00:00");
        let gap = egui::pos2(330., clock.y - 6.);
        phone_gesture(&ctx, &mut app, size, gap, gap - Vec2::X * 60.);
        let st = app.editor.as_ref().unwrap();
        let t = st.playhead_sec;
        assert!(t > 0. && st.inspector_open);
        let tick = egui::pos2(330., clock.y - 22.);
        phone_gesture(&ctx, &mut app, size, tick, tick);
        let st = app.editor.as_ref().unwrap();
        assert!(st.playhead_sec > t && st.inspector_open);
    }

    #[test]
    fn phone_transform_background_taps_close_only_on_phones() {
        for (w, h) in [(258., 578.), (412., 924.), (768., 1024.)] {
            let size = Vec2::new(w, h);
            let tablet = w > 600.;
            let targets = if w < 300. { 3 } else { 4 };
            for target in 0..targets {
                let ctx = egui::Context::default();
                theme::apply(&ctx);
                let mut app = editor();
                let state = app.editor.as_mut().unwrap();
                state.layers.clear();
                state.add_layer(LayerKind::Null, "Null", "Null", Color32::WHITE);
                let history = state.undo_stack.len();
                state.tab = InspectorTab::Transform;
                for _ in 0..3 {
                    render_size(&ctx, &mut app, size, vec![]);
                }
                let row = phone_label(&ctx, &mut app, size, "Null 1");
                let pos = match target {
                    0 => egui::pos2(w * 0.65, 64.),
                    1 => egui::pos2(w * 0.4, row.y - if w < 300. { 102. } else { 130. }),
                    2 => egui::pos2(w * 0.26, row.y),
                    _ => egui::pos2(w * 0.26, row.y - 20.),
                };
                phone_gesture(&ctx, &mut app, size, pos, pos);
                let labels = render_size(&ctx, &mut app, size, vec![]);
                let state = app.editor.as_ref().unwrap();
                assert_eq!(state.inspector_open, tablet, "{size:?} tap {pos:?}");
                assert_eq!(state.selected_layer.is_some(), tablet);
                assert_eq!(
                    labels.iter().any(|(s, _)| s == "Swipe here to move layer"),
                    tablet
                );
                assert_eq!(state.undo_stack.len(), history);
                assert_eq!(state.playhead_sec, 0.);
            }
        }
    }

    #[test]
    fn phone_transform_background_leaves_controls_and_swipes_alone() {
        let size = Vec2::new(412., 924.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        app.editor.as_mut().unwrap().tab = InspectorTab::Transform;
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let pad = phone_label(&ctx, &mut app, size, "Swipe here to move layer");
        let ruler = phone_label(&ctx, &mut app, size, "00:00:00");
        let scrub = egui::pos2(ruler.x + 40., ruler.y);
        phone_gesture(&ctx, &mut app, size, scrub, scrub);
        let st = app.editor.as_ref().unwrap();
        assert!(st.inspector_open && st.playhead_sec > 0.);
        let margin = egui::pos2(160., 78.);
        let fit = egui::pos2(23., 65.);
        for (a, b) in [
            (margin, margin + Vec2::X * 60.),
            (pad, pad + Vec2::X * 35.),
            (fit, fit),
        ] {
            phone_gesture(&ctx, &mut app, size, a, b);
            let st = app.editor.as_ref().unwrap();
            assert!(st.inspector_open);
            assert_eq!(st.tab, InspectorTab::Transform);
        }
        let st = app.editor.as_ref().unwrap();
        assert!(st.stage_tools);
        assert_ne!(st.layers[0].position, [0.5, 0.5]);
    }

    #[test]
    fn portrait_transform_keeps_playback_and_selected_track_above_the_pad() {
        for (w, h) in [
            (258., 580.),
            (320., 640.),
            (390., 844.),
            (768., 1024.),
            (1024., 768.),
            (1440., 900.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            let size = Vec2::new(w, h);
            render_size(&ctx, &mut app, size, vec![]);
            let state = app.editor.as_mut().unwrap();
            state.tab = InspectorTab::Transform;
            let time = state.timecode();
            let selected = state.selected().unwrap().name.clone();
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let labels = render_size(&ctx, &mut app, size, vec![]);
            let find = |text: &str| {
                labels
                    .iter()
                    .find(|(s, _)| s == text)
                    .unwrap_or_else(|| panic!("{size:?} {text} in {labels:?}"))
                    .1
            };
            let pad = find("Swipe here to move layer");
            if h > w {
                let clock = find(&time);
                assert!((clock.center().x - w / 2.).abs() < 2.);
                let track = find(&selected);
                assert!(clock.bottom() <= track.top() && track.bottom() < pad.top());
                assert!(pad.left() > 0. && pad.right() < w && pad.bottom() < h);
                assert!(!labels.iter().any(|(s, _)| s == "Done"));
            } else {
                assert!(pad.center().x > w - 365.);
            }
        }
    }

    #[test]
    fn last_track_stays_visible_when_rotating_back_to_a_small_phone() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.project.width = state.project.height;
        for _ in 0..17 {
            state.add_layer(LayerKind::Shape, "Foreground", "Circle", Color32::WHITE);
        }
        let bottom = state.layers.last_mut().unwrap();
        bottom.name = "Background".into();
        let id = bottom.id.clone();
        state.select_layer(Some(id));
        for (w, h) in [
            (390., 844.),
            (360., 740.),
            (667., 375.),
            (1024., 768.),
            (1440., 900.),
            (768., 1024.),
            (320., 640.),
            (258., 580.),
        ] {
            let size = Vec2::new(w, h);
            render_size(&ctx, &mut app, size, vec![]);
            app.editor.as_mut().unwrap().tab = InspectorTab::Transform;
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(
                labels.iter().any(|(text, _)| text == "Background"),
                "{size:?} {labels:?}"
            );
        }
    }

    #[test]
    fn phone_effect_search_and_back_keep_the_selected_layer() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(320., 640.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        let selected = state.selected_layer.clone();
        state.tab = InspectorTab::Browser;
        state.effect_search = "chroma key".into();
        render_size(&ctx, &mut app, size, vec![]);
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(labels.iter().any(|(s, _)| s == "RESULTS (2)"), "{labels:?}");
        assert!(labels.iter().any(|(s, _)| s == "Chroma Key"));
        for tab in [InspectorTab::Effects, InspectorTab::LayerActions] {
            let pos = egui::pos2(21., 21.);
            for pressed in [true, false] {
                render_size(
                    &ctx,
                    &mut app,
                    size,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            render_size(&ctx, &mut app, size, vec![]);
            let state = app.editor.as_ref().unwrap();
            assert_eq!(state.selected_layer, selected);
            assert_eq!(state.tab, tab);
        }
    }

    #[test]
    fn phone_curve_drag_changes_one_segment_and_undo_restores_it() {
        use crate::animation::Curve;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 740.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        for t in [0., 1., 2.] {
            state.seek(t);
            inspector::keyframe(state);
        }
        let initial = Curve::Cubic([0.45, 0., 0.55, 1.]);
        state.selected_mut().unwrap().transform_keyframes[0].curve = Some(initial);
        state.seek(0.4);
        state.transform_curve_open = true;
        let history = state.undo_stack.len();
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let start = egui::pos2(166., 715.);
        let end = egui::pos2(116., 643.);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render_size(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        for i in 1..=4 {
            render_size(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::PointerMoved(start.lerp(end, i as f32 / 4.))],
            );
        }
        render_size(&ctx, &mut app, size, vec![button(end, false)]);
        let state = app.editor.as_mut().unwrap();
        let keys = &state.selected().unwrap().transform_keyframes;
        assert!(matches!(keys[0].curve,Some(Curve::Cubic([x,y,_,_])) if x<0.32 && y>0.35));
        assert_eq!(keys[1].curve, None);
        assert_eq!(state.undo_stack.len(), history + 1);
        state.undo();
        assert_eq!(
            state.selected().unwrap().transform_keyframes[0].curve,
            Some(initial)
        );
    }

    #[test]
    fn dedicated_position_does_not_overwrite_combined_key() {
        use crate::animation::Channel;
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.layers[0].position = [0.3, 0.4];
        inspector::keyframe(s);
        s.transform_channel = Channel::X;
        inspector::keyframe(s);
        s.layers[0].position = [0.75, 0.25];
        s.layers[0].update_pose_keys(0., 0.01);
        s.seek(0.);
        assert_eq!(s.layers[0].position, [0.75, 0.25]);
        inspector::keyframe(s);
        s.seek(0.);
        assert_eq!(s.layers[0].position, [0.3, 0.25]);
        s.add_layer(LayerKind::Null, "Null", "Null", Color32::WHITE);
        assert_eq!(s.transform_channel, Channel::All);
    }

    #[test]
    fn phone_add_object_and_create_parent_by_touch() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 740.);
        let tap = |app: &mut MotionApp, pos: egui::Pos2| {
            for pressed in [true, false] {
                render_size(
                    &ctx,
                    app,
                    size,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            render_size(&ctx, app, size, vec![]);
        };
        let find = |app: &mut MotionApp, name: &str| {
            let labels = render_size(&ctx, app, size, vec![]);
            labels
                .iter()
                .find(|(text, _)| text == name)
                .unwrap_or_else(|| panic!("missing {name} in {labels:?}"))
                .1
                .center()
        };
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, egui::pos2(21., 21.));
        assert!(!app.editor.as_ref().unwrap().inspector_open);
        tap(&mut app, egui::pos2(324., 704.));
        let object = find(&mut app, "Object");
        tap(&mut app, object);
        let null = find(&mut app, "Null");
        tap(&mut app, null);
        let state = app.editor.as_ref().unwrap();
        assert_eq!(state.selected().unwrap().kind, LayerKind::Null);
        assert_eq!(state.tab, InspectorTab::Transform);
        tap(&mut app, egui::pos2(size.x - 22., 21.));
        let new = find(&mut app, "+ New Null parent");
        tap(&mut app, new);
        let state = app.editor.as_ref().unwrap();
        assert_eq!(state.layers.len(), 4);
        assert_eq!(
            state.layers[1].binding.as_ref().unwrap().parent_id.as_ref(),
            state.selected_layer.as_ref()
        );
    }

    fn click(ctx: &egui::Context, app: &mut MotionApp, pos: egui::Pos2) {
        let pointer = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(
            ctx,
            app,
            1280.0,
            vec![egui::Event::PointerMoved(pos), pointer(true)],
        );
        render(ctx, app, 1280.0, vec![pointer(false)]);
        render(ctx, app, 1280.0, vec![]);
    }
    fn drag(ctx: &egui::Context, app: &mut MotionApp, start: egui::Pos2, end: egui::Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render(
            ctx,
            app,
            1280.,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        for step in 1..=4 {
            render(
                ctx,
                app,
                1280.,
                vec![egui::Event::PointerMoved(start.lerp(end, step as f32 / 4.))],
            );
        }
        render(ctx, app, 1280., vec![button(end, false)]);
    }

    #[test]
    fn drawing_history_uses_modifiers_at_key_press() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render(&ctx, &mut app, 1280., vec![]);
        click(&ctx, &mut app, egui::pos2(24., 78.));
        drag(
            &ctx,
            &mut app,
            egui::pos2(385., 208.),
            egui::pos2(549., 323.),
        );
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.layers[0].kind, LayerKind::Drawing);
        assert_eq!(state.layers[0].strokes.len(), 1);
        let points = state.layers[0].strokes[0].points.clone();
        // Include the original press, even when egui detects the drag later.
        assert_eq!(points.len(), 5);
        assert!((points[0][0] - 0.365).abs() < 0.01);
        assert!((points[4][0] - 0.595).abs() < 0.01);
        state.sync_project().unwrap();
        state.dirty = false;

        // The OS can deliver the entire shortcut before the next repaint.
        let shortcut = |app: &mut MotionApp, key, modifiers| {
            let event = |pressed| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            };
            render(
                &ctx,
                app,
                1280.,
                vec![
                    egui::Event::ModifiersChanged(modifiers),
                    event(true),
                    event(false),
                    egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                ],
            );
        };
        let command = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
        for (key, modifiers) in [
            (egui::Key::Y, command),
            (egui::Key::Z, command | egui::Modifiers::SHIFT),
        ] {
            shortcut(&mut app, egui::Key::Z, command);
            let state = app.editor.as_mut().unwrap();
            assert!(state.layers[0].strokes.is_empty());
            assert!(state.dirty);
            state.sync_project().unwrap();
            assert_eq!(
                state.project.metadata["exoalign.editor.layers"][0]["strokes"],
                serde_json::json!([])
            );
            shortcut(&mut app, key, modifiers);
            assert_eq!(
                app.editor.as_ref().unwrap().layers[0].strokes[0].points,
                points
            );
        }
    }

    #[test]
    fn camera_and_transport_edits_survive_reopening() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render(&ctx, &mut app, 1280., vec![]);
        render(&ctx, &mut app, 1280., vec![]);
        for label in ["+ Add", "Object", "Camera"] {
            let labels = render(&ctx, &mut app, 1280., vec![]);
            let button = labels
                .iter()
                .find(|(text, _)| text == label)
                .unwrap_or_else(|| panic!("Missing {label} in {labels:?}"))
                .1
                .center();
            click(&ctx, &mut app, button);
        }
        let state = app.editor.as_ref().unwrap();
        assert_eq!(state.tab, InspectorTab::Camera);
        let original_fov = state.fov;
        let history = state.undo_stack.len();
        drag(
            &ctx,
            &mut app,
            egui::pos2(1105., 150.),
            egui::pos2(1145., 135.),
        );
        let state = app.editor.as_ref().unwrap();
        let adjusted_fov = state.fov;
        assert_ne!(adjusted_fov, original_fov);
        assert_eq!(state.undo_stack.len(), history + 1);

        // Scrub, mark, rewind, play a few frames, pause and mark again.
        for (x, y) in [(748., 582.), (530., 551.), (405., 551.), (446., 551.)] {
            click(&ctx, &mut app, egui::pos2(x, y));
        }
        assert!(app.editor.as_ref().unwrap().playing);
        render(&ctx, &mut app, 1280., vec![]);
        click(&ctx, &mut app, egui::pos2(446., 551.));
        click(&ctx, &mut app, egui::pos2(530., 551.));
        let state = app.editor.as_mut().unwrap();
        assert!(!state.playing);
        state.sync_project().unwrap();
        let reopened = EditorState::new(state.project.clone(), None);
        assert_eq!(reopened.layers[0].kind, LayerKind::Camera);
        assert_eq!(reopened.fov, adjusted_fov);
        assert_eq!(reopened.markers.len(), 2);
        assert!(reopened.markers[0] > 0. && reopened.markers[0] < reopened.markers[1]);
    }

    #[test]
    fn canvas_and_clip_drags_are_single_undo_steps() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render(&ctx, &mut app, 1280., vec![]);
        let labels = render(&ctx, &mut app, 1280., vec![]);
        let add = labels
            .iter()
            .find(|(s, _)| s == "+ Add")
            .unwrap()
            .1
            .center();
        let center = egui::pos2((48. + add.x + 38.) / 2., 287.);
        let state = app.editor.as_ref().unwrap();
        let before = state.undo_stack.len();
        let original = state.layers[0].position;
        drag(&ctx, &mut app, center, center + egui::vec2(72., 3.));
        let state = app.editor.as_mut().unwrap();
        assert!(state.layers[0].position[0] > original[0]);
        assert_eq!(state.layers[0].position[1], 0.5);
        assert_eq!(state.undo_stack.len(), before + 1);
        assert!(state.viewport_drag.is_none());
        state.undo();
        assert_eq!(state.layers[0].position, original);
        let labels = render(&ctx, &mut app, 1280., vec![]);
        let clip = labels
            .iter()
            .find(|(s, r)| s == "Rectangle 1" && r.center().y > 560.)
            .unwrap()
            .1
            .center();
        drag(&ctx, &mut app, clip, clip + egui::vec2(56., 0.));
        let state = app.editor.as_mut().unwrap();
        assert!(state.layers[0].start_sec > 0.);
        assert!((state.layers[0].end_sec - state.layers[0].start_sec - 12.).abs() < 0.001);
        assert!(state.timeline_drag_start.is_none());
        assert_eq!(state.undo_stack.len(), before + 1);
        state.undo();
        assert_eq!(state.layers[0].start_sec, 0.);
    }

    #[test]
    fn group_edit_routes_and_breadcrumb_preserve_history() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.selected_ids = state.layers.iter().map(|l| l.id.clone()).collect();
        assert!(state.create_group_from_selection(state::GroupMode::Normal));
        let group_id = state.layers[0].id.clone();
        let history = state.undo_stack.len();
        render(&ctx, &mut app, 1280., vec![]);
        let click_label = |app: &mut MotionApp, label: &str| {
            let labels = render(&ctx, app, 1280., vec![]);
            let pos = labels
                .iter()
                .find(|(text, _)| text == label)
                .unwrap_or_else(|| panic!("Missing {label} in {labels:?}"))
                .1
                .center();
            click(&ctx, app, pos);
        };
        for route in ["Edit ›", "✎ Edit Group", "Edit\nGroup"] {
            click_label(&mut app, route);
            let state = app.editor.as_ref().unwrap();
            assert_eq!(state.group_path, [group_id.clone()], "{route}");
            assert_eq!(state.active_layers().len(), 2);
            click_label(&mut app, "« Laptop check");
            assert!(app.editor.as_ref().unwrap().group_path.is_empty());
            click(&ctx, &mut app, egui::pos2(705., 609.));
            let state = app.editor.as_ref().unwrap();
            assert_eq!(state.selected_layer.as_ref(), Some(&group_id));
            assert_eq!(state.undo_stack.len(), history);
        }
    }

    #[test]
    fn nested_mask_edit_targets_and_header_actions() {
        use crate::state::GroupMode;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.layers[0].skew_x = 15.0;
        state.selected_ids = state.layers.iter().map(|l| l.id.clone()).collect();
        assert!(state.create_group_from_selection(GroupMode::Exclude));
        state.add_layer(LayerKind::Shape, "Stencil", "Circle", Color32::WHITE);
        state.selected_ids = state.layers.iter().map(|l| l.id.clone()).collect();
        assert!(state.create_group_from_selection(GroupMode::Mask));
        let before = state.undo_stack.len();
        render(&ctx, &mut app, 1280.0, vec![]);
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let edit = labels
            .iter()
            .find(|(s, _)| s == "Edit ›")
            .unwrap()
            .1
            .center();
        click(&ctx, &mut app, edit);
        let state = app.editor.as_ref().unwrap();
        assert_eq!(state.group_path.len(), 1);
        assert_eq!(state.undo_stack.len(), before);
        assert!(state.timeline_drag_start.is_none());
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let edit = labels
            .iter()
            .find(|(s, _)| s == "Edit ›")
            .unwrap()
            .1
            .center();
        click(&ctx, &mut app, edit);
        assert_eq!(app.editor.as_ref().unwrap().group_path.len(), 2);
    }

    #[test]
    fn laptop_transport_and_inspector_clicks() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render(&ctx, &mut app, 1280.0, vec![]);
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let pos = |label: &str| {
            labels
                .iter()
                .find(|(s, _)| s == label)
                .unwrap_or_else(|| panic!("Missing {label} in {labels:?}"))
                .1
                .center()
        };
        let add = pos("+ Add");
        assert!((add.y - 551.0).abs() < 3.0, "{labels:?}");
        click(&ctx, &mut app, add - Vec2::new(48.0, 0.0));
        assert!(app.editor.as_ref().unwrap().is_multi());
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        assert!(
            labels.iter().any(|(s, _)| s == "1 layer selected"),
            "{labels:?}"
        );
        let second = labels
            .iter()
            .find(|(s, _)| s == "Circle 1")
            .unwrap()
            .1
            .center();
        click(&ctx, &mut app, second);
        assert_eq!(app.editor.as_ref().unwrap().selected_ids.len(), 2);
        click(&ctx, &mut app, egui::pos2(79.0, 21.0));
        assert!(!app.editor.as_ref().unwrap().is_multi());
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let button = labels
            .iter()
            .find(|(s, _)| s == "+ Add")
            .unwrap()
            .1
            .center();
        click(&ctx, &mut app, button);
        assert_eq!(app.editor.as_ref().unwrap().tab, InspectorTab::Add);
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let draw = labels
            .iter()
            .find(|(s, _)| s == "Draw")
            .unwrap_or_else(|| panic!("{labels:?}"))
            .1
            .center();
        click(&ctx, &mut app, draw);
        assert_eq!(app.editor.as_ref().unwrap().tab, InspectorTab::Drawing);
    }
    #[test]
    fn inspector_tabs_render_in_both_themes_and_widths() {
        for (width, light) in [(900., true), (1440., false)] {
            let ctx = egui::Context::default();
            if light {
                theme::apply_light(&ctx)
            } else {
                theme::apply(&ctx)
            }
            let mut app = editor();
            render(&ctx, &mut app, width, vec![]);
            for tab in [
                InspectorTab::LayerActions,
                InspectorTab::Info,
                InspectorTab::ColorFill,
                InspectorTab::Blending,
                InspectorTab::BorderShadow,
                InspectorTab::EditShape,
                InspectorTab::Speed,
                InspectorTab::Audio,
                InspectorTab::Transform,
                InspectorTab::Camera,
                InspectorTab::Effects,
                InspectorTab::Browser,
                InspectorTab::Presets,
                InspectorTab::Add,
                InspectorTab::Drawing,
            ] {
                for k in 0..4 {
                    let state = app.editor.as_mut().unwrap();
                    state.tab = tab;
                    state.add_tab = [
                        AddSubTab::Shape,
                        AddSubTab::Object,
                        AddSubTab::Audio,
                        AddSubTab::Media,
                    ][k];
                    state.transform_subtab = [
                        TransformSubTab::Position,
                        TransformSubTab::Rotation,
                        TransformSubTab::Scale,
                        TransformSubTab::Skew,
                    ][k];
                    state.border_shadow_tab = [
                        BorderShadowTab::Stroke,
                        BorderShadowTab::Border,
                        BorderShadowTab::Shadow,
                    ][k % 3];
                    state.selected_mut().unwrap().fill_mode = [
                        FillMode::Solid,
                        FillMode::Gradient,
                        FillMode::Media,
                        FillMode::None,
                    ][k];
                    let labels = render(&ctx, &mut app, width, vec![]);
                    assert!(
                        labels
                            .iter()
                            .any(|(_, r)| r.center().x > width - 310.0 && r.center().y < 42.0),
                        "{tab:?} {labels:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn preview_rail_quality_motion_blur_and_zoom_controls_are_separate_and_work() {
        let size = Vec2::new(360., 716.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        {
            let st = app.editor.as_mut().unwrap();
            st.stage_tools = true;
            st.inspector_open = false;
            st.show_grid = false;
        }
        for _ in 0..2 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let labels = render_size(&ctx, &mut app, size, vec![]);
        let find = |labels: &[(String, egui::Rect)], target: &str| {
            labels
                .iter()
                .find(|(text, rect)| text == target && rect.center().x > 250.)
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("missing {target}: {labels:?}"))
        };
        let auto = find(&labels, "Auto");
        let mb = find(&labels, "MB");
        let plus = find(&labels, "+");
        let minus = find(&labels, "−");
        let zoom = find(&labels, "100%");
        for (a, b) in [
            (auto, mb),
            (plus, minus),
            (auto, plus),
            (mb, plus),
            (minus, zoom),
        ] {
            assert!(!a.intersects(b), "controls overlap: {a:?} and {b:?}");
        }
        assert!(zoom.top() >= minus.bottom().min(plus.bottom()) - 0.5);
        let tap = |app: &mut MotionApp, pos| phone_gesture(&ctx, app, size, pos, pos);
        tap(&mut app, mb.center());
        {
            let st = app.editor.as_ref().unwrap();
            assert_eq!(st.motion_blur_samples, crate::state::DEFAULT_MOTION_BLUR_SAMPLES);
            assert_eq!(
                st.project.metadata[crate::state::MOTION_BLUR_METADATA_KEY],
                serde_json::json!(6)
            );
            assert!(st.dirty);
        }
        tap(&mut app, auto.center());
        assert_eq!(app.editor.as_ref().unwrap().preview_quality, 1.0);
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(labels
            .iter()
            .any(|(text, rect)| text == "Full" && rect.center().x > 250.));
        let mb = find(&labels, "MB");
        tap(&mut app, mb.center());
        assert_eq!(app.editor.as_ref().unwrap().motion_blur_samples, 1);
        let labels = render_size(&ctx, &mut app, size, vec![]);
        let minus = find(&labels, "−");
        tap(&mut app, minus.center());
        assert_eq!(app.editor.as_ref().unwrap().zoom_pct, 90);
        let labels = render_size(&ctx, &mut app, size, vec![]);
        let zoom = find(&labels, "90%");
        tap(&mut app, zoom.center());
        assert_eq!(app.editor.as_ref().unwrap().zoom_pct, 100);
    }
}
