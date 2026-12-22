use crate::state::{EditorState, InspectorTab, ProjectPage};
use crate::{inspector, state, theme, timeline, viewport, widgets};
use eframe::egui::{self, Color32, RichText, Vec2};
use exoalign_shared::project::Project;
#[cfg(not(target_arch = "wasm32"))]
use exoalign_shared::storage::{load_project, save_project};
use std::path::PathBuf;
use web_time::Instant;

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
const CONTENT_SIDE_PADDING: [f32; 3] = [26.0, 22.0, 14.0];
const TEMPLATE_CIRCLE_ITEM_WIDTH: f32 = 82.0;
const TEMPLATE_CIRCLE_ITEM_HEIGHT: f32 = 120.0;
const TEMPLATE_CIRCLE_RING_LEFT: f32 = 5.0;
const TEMPLATE_CIRCLE_RING_RIGHT: f32 = 77.0;
const MOBILE_TEMPLATE_RAIL_PADDING: f32 = 12.0;
const MOBILE_TEMPLATE_RIGHT_PADDING: f32 = 4.0;
const MOBILE_TEMPLATE_EDGE_SAFETY: f32 = 1.0;

fn is_mobile_layout(width: f32) -> bool {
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
                for (target_page, label, icon) in [
                    (ProjectPage::Home, "Home", MobileNavIcon::Home),
                    (
                        ProjectPage::Tutorials,
                        "Tutorials",
                        MobileNavIcon::Tutorials,
                    ),
                    (ProjectPage::Projects, "Projects", MobileNavIcon::Projects),
                    (
                        ProjectPage::Templates,
                        "Templates",
                        MobileNavIcon::Templates,
                    ),
                ] {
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

fn draw_mobile_navigation(ui: &mut egui::Ui, page: &mut ProjectPage, create_dialog: &mut bool) {
    let palette = theme::palette();
    let rect = ui.available_rect_before_wrap();
    ui.set_clip_rect(rect.expand(16.0));
    let painter = ui.painter();
    for (top, opacity) in [(16.0, 0.2), (12.0, 0.4), (8.0, 0.7), (4.0, 1.0)] {
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::Pos2::new(rect.left(), rect.top() - top),
                egui::Pos2::new(rect.right(), rect.top() - top + 4.0),
            ),
            0.0,
            color_with_opacity(palette.shadow_color, opacity),
        );
    }
    painter.rect_filled(rect, 0.0, palette.panel);
    painter.line_segment(
        [rect.left_top(), rect.right_top()],
        egui::Stroke::new(1.0, palette.border),
    );

    let horizontal_padding = 14.0;
    let column_width = (rect.width() - horizontal_padding * 2.0) / 5.0;
    let create_width = 56.0;
    let mut x = rect.left() + horizontal_padding;
    for (target_page, label, icon) in [
        (ProjectPage::Home, "Home", MobileNavIcon::Home),
        (
            ProjectPage::Tutorials,
            "Tutorials",
            MobileNavIcon::Tutorials,
        ),
        (ProjectPage::Projects, "Projects", MobileNavIcon::Projects),
        (
            ProjectPage::Templates,
            "Templates",
            MobileNavIcon::Templates,
        ),
    ] {
        let button_rect = egui::Rect::from_min_size(
            egui::Pos2::new(x, rect.top() + 10.0),
            Vec2::new(column_width, 52.0),
        );
        let response = ui.interact(
            button_rect,
            ui.make_persistent_id(("mobile-nav", label)),
            egui::Sense::click(),
        );
        let active = *page == target_page;
        let icon_wrap = egui::Rect::from_center_size(
            egui::Pos2::new(button_rect.center().x, button_rect.top() + 16.0),
            Vec2::new(52.0, 32.0),
        );
        if active {
            painter.rect_filled(icon_wrap, 16.0, palette.accent_soft);
        }
        let icon_color = if active {
            palette.accent_dark
        } else {
            palette.text_muted
        };
        draw_mobile_nav_icon(
            &painter,
            icon,
            egui::Rect::from_center_size(icon_wrap.center(), Vec2::splat(20.0)),
            icon_color,
        );
        let label_pos = egui::Pos2::new(button_rect.center().x, button_rect.bottom() - 7.0);
        let label_color = if active {
            palette.text
        } else {
            palette.text_muted
        };
        let label_size = if active { 12.0 } else { 11.5 };
        painter.text(
            label_pos,
            egui::Align2::CENTER_CENTER,
            label,
            if active {
                theme::font_semibold(label_size)
            } else {
                theme::font_medium(label_size)
            },
            label_color,
        );
        if response.clicked() {
            *page = target_page;
        }
        x += column_width;
        if target_page == ProjectPage::Tutorials {
            let create_rect = egui::Rect::from_min_size(
                egui::Pos2::new(x + (column_width - create_width) * 0.5, rect.top() + 6.0),
                Vec2::new(create_width, create_width),
            );
            let create_response = ui.interact(
                create_rect,
                ui.make_persistent_id("mobile-nav-create"),
                egui::Sense::click(),
            );
            painter.rect_filled(create_rect.expand(8.0), 24.0, palette.accent_soft);
            painter.rect_filled(create_rect, 18.0, palette.accent);
            painter.text(
                create_rect.center(),
                egui::Align2::CENTER_CENTER,
                "+",
                egui::FontId::proportional(26.0),
                palette.accent_text,
            );
            if create_response.clicked() {
                *create_dialog = true;
            }
            x += column_width;
        }
    }
}

fn draw_mobile_brand_logo(ui: &mut egui::Ui) {
    let palette = theme::palette();
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let stroke = egui::Stroke::new(2.6, palette.text);
    for radius in [10.0, 7.0, 4.0] {
        let points = (0..=48)
            .map(|index| {
                let angle =
                    -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * 1.5 * index as f32 / 48.0;
                rect.center() + Vec2::new(angle.cos() * radius, angle.sin() * radius)
            })
            .collect::<Vec<_>>();
        painter.add(egui::Shape::line(points, stroke));
    }
}

fn draw_mobile_header_action(ui: &mut egui::Ui, upload: bool) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.circle_filled(
        rect.center(),
        19.0,
        if upload {
            if response.hovered() {
                palette.upload_hover
            } else {
                palette.upload_bg
            }
        } else if response.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        },
    );
    let icon_color = if upload {
        palette.upload_fg
    } else {
        palette.text_muted
    };
    let stroke = egui::Stroke::new(1.8, icon_color);
    if upload {
        painter.line_segment(
            [
                egui::Pos2::new(rect.center().x, rect.top() + 9.0),
                egui::Pos2::new(rect.center().x, rect.bottom() - 12.0),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::Pos2::new(rect.center().x - 5.0, rect.top() + 14.0),
                egui::Pos2::new(rect.center().x, rect.top() + 9.0),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::Pos2::new(rect.center().x, rect.top() + 9.0),
                egui::Pos2::new(rect.center().x + 5.0, rect.top() + 14.0),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::Pos2::new(rect.left() + 10.0, rect.bottom() - 13.0),
                egui::Pos2::new(rect.left() + 10.0, rect.bottom() - 9.0),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::Pos2::new(rect.left() + 10.0, rect.bottom() - 9.0),
                egui::Pos2::new(rect.right() - 10.0, rect.bottom() - 9.0),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::Pos2::new(rect.right() - 10.0, rect.bottom() - 9.0),
                egui::Pos2::new(rect.right() - 10.0, rect.bottom() - 13.0),
            ],
            stroke,
        );
    } else {
        for y in [rect.top() + 12.0, rect.center().y, rect.bottom() - 12.0] {
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 11.0, y),
                    egui::Pos2::new(rect.right() - 11.0, y),
                ],
                stroke,
            );
        }
    }
    response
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

fn draw_header_upload_button(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::palette();
    let label = "Upload XML";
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
        label,
        font,
        palette.upload_fg,
    );
    response.on_hover_text("Upload XML or JSON file")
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
    search_text: &mut String,
    settings_open: &mut bool,
    mobile: bool,
) -> Option<HeaderAction> {
    let mut action = None;
    let palette = theme::palette();
    let header_area = ui.available_rect_before_wrap();
    if mobile {
        ui.horizontal(|ui| {
            ui.horizontal(|ui| {
                draw_mobile_brand_logo(ui);
                ui.add_space(8.0);
                ui.label(
                    RichText::new("ExoAlight")
                        .font(theme::font_extrabold(16.5))
                        .extra_letter_spacing(-0.36)
                        .color(palette.text),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if draw_mobile_header_action(ui, false)
                    .on_hover_text("Settings")
                    .clicked()
                {
                    action = Some(HeaderAction::Settings);
                }
                ui.add_space(8.0);
                if draw_mobile_header_action(ui, true)
                    .on_hover_text("Upload XML or JSON file")
                    .clicked()
                {
                    action = Some(HeaderAction::OpenProject);
                }
            });
        });
        ui.add_space(12.0);
        let search_width = ui.available_width();
        ui.allocate_ui(Vec2::new(search_width, 42.0), |ui| {
            let rect = ui.available_rect_before_wrap();
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 21.0, palette.input_bg);
            painter.rect_stroke(
                rect,
                21.0,
                egui::Stroke::new(1.0, palette.border),
                egui::StrokeKind::Inside,
            );
            draw_mobile_search_icon(
                &painter,
                egui::Rect::from_center_size(
                    egui::Pos2::new(rect.left() + 22.0, rect.center().y),
                    Vec2::splat(16.0),
                ),
            );
            let clear_width = if search_text.is_empty() { 0.0 } else { 28.0 };
            let input_width = search_width - 40.0 - 14.0 - clear_width;
            ui.horizontal(|ui| {
                ui.add_space(40.0);
                let search = egui::TextEdit::singleline(search_text)
                    .hint_text(
                        RichText::new("Search projects, templates, or tutorials...")
                            .color(palette.text_dim),
                    )
                    .font(egui::FontId::proportional(14.0))
                    .text_color(palette.text)
                    .desired_width(input_width)
                    .margin(Vec2::ZERO)
                    .align(egui::Align2::LEFT_CENTER)
                    .frame(egui::Frame::NONE);
                ui.add_sized([input_width, 42.0], search);
                if !search_text.is_empty()
                    && ui
                        .add_sized([28.0, 28.0], egui::Button::new("✕").frame(false))
                        .clicked()
                {
                    search_text.clear();
                }
            });
        });
    } else {
        let viewport_width = ui.ctx().input(|input| input.content_rect().width());
        let available_width = ui.available_width();
        let (_, _, _, controls_width) = content_layout_widths(available_width, viewport_width);
        let upload_width = header_upload_button_width(ui);
        let search_width = (controls_width - upload_width - 38.0 - 10.0)
            .min(460.0)
            .max(180.0);
        let (search_rect, upload_rect, menu_rect) =
            desktop_header_control_rects(header_area, viewport_width, search_width, upload_width);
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
                "Upload XML".to_owned(),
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
    ui.allocate_ui_with_layout(
        Vec2::new(width, 32.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(RichText::new(title).font(title_font).color(palette.text));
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
    emoji: &str,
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
    painter.text(
        circle_center,
        egui::Align2::CENTER_CENTER,
        emoji,
        theme::font_regular(if mobile { 25.0 } else { 31.0 }),
        palette.text_on_art,
    );
    let label_pos = egui::Pos2::new(rect.center().x, rect.top() + ring_diameter + 13.0);
    let label_color = palette.text;
    if label == "Romantic Anime" {
        painter.text(
            label_pos,
            egui::Align2::CENTER_TOP,
            "Romantic",
            theme::font_medium(12.5),
            label_color,
        );
        painter.text(
            egui::Pos2::new(label_pos.x, label_pos.y + 14.4),
            egui::Align2::CENTER_TOP,
            "Anime",
            theme::font_medium(12.5),
            label_color,
        );
    } else {
        painter.text(
            label_pos,
            egui::Align2::CENTER_TOP,
            label,
            theme::font_medium(12.5),
            label_color,
        );
    }
    response
}

fn draw_template_circles(ui: &mut egui::Ui, mobile: bool, search_text: &str) -> bool {
    let gradients = theme::palette().template_circle_gradients;
    let templates = [
        ("For You", "✨", gradients[0][0], gradients[0][1]),
        ("Romantic Anime", "🌅", gradients[1][0], gradients[1][1]),
        ("Chibi", "🧸", gradients[2][0], gradients[2][1]),
        ("Car", "🏎️", gradients[3][0], gradients[3][1]),
        ("Velocity", "⚡", gradients[4][0], gradients[4][1]),
        ("Typography", "Aa", gradients[5][0], gradients[5][1]),
    ];
    let query = search_text.trim().to_ascii_lowercase();
    let mut clicked = false;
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
        for (label, emoji, start, end) in templates {
            if query.is_empty() || label.to_ascii_lowercase().contains(&query) {
                if template_circle(ui, label, emoji, start, end, mobile).clicked() {
                    clicked = true;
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

fn project_fps(project: &serde_json::Value) -> u64 {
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

fn draw_project_thumbnail(painter: &egui::Painter, thumb: egui::Rect) {
    let [top, bottom] = theme::palette().project_thumbnail_gradient;
    let radius = thumb.width().min(thumb.height()).min(11.0);
    let corners = [
        (
            egui::Pos2::new(thumb.left() + radius, thumb.top() + radius),
            -std::f32::consts::PI,
        ),
        (
            egui::Pos2::new(thumb.right() - radius, thumb.top() + radius),
            -std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::Pos2::new(thumb.right() - radius, thumb.bottom() - radius),
            0.0,
        ),
        (
            egui::Pos2::new(thumb.left() + radius, thumb.bottom() - radius),
            std::f32::consts::FRAC_PI_2,
        ),
    ];
    let mut outline = Vec::with_capacity(36);
    for (center, start_angle) in corners {
        for segment in 0..=8 {
            let angle = start_angle + std::f32::consts::FRAC_PI_2 * segment as f32 / 8.0;
            outline.push(center + Vec2::new(angle.cos() * radius, angle.sin() * radius));
        }
    }

    let color_at = |pos: egui::Pos2| {
        let t = (((pos.x - thumb.left()) / thumb.width())
            + ((pos.y - thumb.top()) / thumb.height()))
            * 0.5;
        Color32::from_rgb(
            (top.r() as f32 + (bottom.r() as f32 - top.r() as f32) * t).round() as u8,
            (top.g() as f32 + (bottom.g() as f32 - top.g() as f32) * t).round() as u8,
            (top.b() as f32 + (bottom.b() as f32 - top.b() as f32) * t).round() as u8,
        )
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(thumb.center(), color_at(thumb.center()));
    for point in &outline {
        mesh.colored_vertex(*point, color_at(*point));
    }
    for index in 0..outline.len() {
        let current = index as u32 + 1;
        let next = ((index + 1) % outline.len()) as u32 + 1;
        mesh.add_triangle(0, current, next);
    }
    painter.add(egui::Shape::mesh(mesh));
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
    painter.text(
        circle_rect.center(),
        egui::Align2::CENTER_CENTER,
        "+",
        egui::FontId::proportional(22.0),
        palette.accent_text,
    );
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
) -> Option<ProjectCardAction> {
    let palette = theme::palette();
    let height = if mobile { 92.0 } else { 112.0 };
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
    draw_project_thumbnail(&painter, thumb);
    painter.text(
        thumb.center(),
        egui::Align2::CENTER_CENTER,
        project_ratio(project),
        egui::FontId::proportional(13.0),
        palette.text_on_art,
    );
    let badge_rect = egui::Rect::from_center_size(
        egui::Pos2::new(thumb.center().x, thumb.bottom() - 10.0),
        Vec2::new(60.0, 16.0),
    );
    painter.rect_filled(badge_rect, 6.0, palette.thumbnail_overlay);
    painter.text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        "00:00:15",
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
    let meta_col2 = text_left + 82.0;
    let meta_row2 = meta_y + 18.0;
    let meta_icon_size = Vec2::splat(12.0);
    let meta_font = theme::font_mono(10.5);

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
        "49.1KB",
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
    let project_height = if mobile { 92.0 } else { 112.0 };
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
                            if let Some(project_action) = project_card(ui, project, mobile) {
                                action = Some(project_action);
                            }
                        });
                    }
                }
            }
        });
    }
    if let Some(action) = action {
        app.handle_project_card_action(ctx, action);
    }
}

fn draw_started_card(
    ui: &mut egui::Ui,
    title: &str,
    description: &str,
    duration: &str,
    icon: widgets::Icon,
    fill: Color32,
    description_color: Color32,
    mobile: bool,
) -> egui::Response {
    let palette = theme::palette();
    let height = if mobile { 140.0 } else { 168.0 };
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::click(),
    );
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(
            rect.translate(Vec2::new(0.0, 3.0)).expand(3.0),
            20.0,
            palette.shadow_color,
        );
    }
    painter.rect_filled(rect, 18.0, fill);
    widgets::paint_icon(
        &painter,
        icon,
        egui::Rect::from_min_size(
            egui::Pos2::new(rect.left() + 24.0, rect.top() + 24.0),
            Vec2::splat(30.0),
        ),
        palette.text_muted,
    );
    painter.text(
        egui::Pos2::new(
            rect.left() + 24.0,
            rect.top() + if mobile { 57.0 } else { 66.0 },
        ),
        egui::Align2::LEFT_CENTER,
        title,
        theme::font_extrabold(19.0),
        palette.text,
    );
    let description_font = theme::font_regular(13.5);
    let description = ui.ctx().fonts_mut(|fonts| {
        fonts.layout(
            description.to_owned(),
            description_font,
            description_color,
            (rect.width() - 48.0).max(0.0),
        )
    });
    painter.galley(
        egui::Pos2::new(
            rect.left() + 24.0,
            rect.top() + if mobile { 73.0 } else { 88.0 },
        ),
        description,
        description_color,
    );
    let arrow_center = egui::Pos2::new(rect.right() - 24.0, rect.bottom() - 24.0);
    painter.circle_filled(arrow_center, 18.0, palette.started_arrow_bg);
    painter.text(
        arrow_center,
        egui::Align2::CENTER_CENTER,
        "→",
        theme::font_semibold(16.0),
        palette.text_on_art,
    );
    painter.text(
        egui::Pos2::new(arrow_center.x - 26.0, arrow_center.y),
        egui::Align2::RIGHT_CENTER,
        duration,
        theme::font_semibold(13.5),
        palette.text,
    );
    response
}

fn draw_home_content(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut MotionApp) {
    let palette = theme::palette();
    let mobile = is_home_mobile_layout(ui.ctx().input(|input| input.content_rect().width()));
    ui.add_space(if mobile { 16.0 } else { 26.0 });
    if draw_section_header(ui, "Explore Templates", true) {
        app.page = ProjectPage::Templates;
    }
    if draw_template_circles(ui, mobile, &app.search_text) {
        app.page = ProjectPage::Templates;
    }
    ui.add_space(if mobile { 22.0 } else { 28.0 });
    if draw_section_header(ui, "Latest projects", true) {
        app.page = ProjectPage::Projects;
    }
    draw_project_grid(ui, ctx, app, true, Some(5));
    ui.add_space(if mobile { 22.0 } else { 28.0 });
    let _ = draw_section_header(ui, "Get started", false);
    let available_width = ui.available_width();
    let (columns, gap, card_width) = started_grid_layout(available_width, mobile);
    let started_cards = [
        (
            "Watch Our Tutorials",
            "Learn motion curves, layers, camera focus, and transitions from ExoAlight.",
            "15 min",
            widgets::Icon::Layers,
            palette.started_lavender,
            palette.started_lavender_desc,
        ),
        (
            "Create a Project",
            "Create a project in ExoAlight with custom resolution, FPS, and aspect ratio.",
            "2 min",
            widgets::Icon::Star,
            palette.started_ice,
            palette.started_ice_desc,
        ),
    ];
    let first_row_end = columns.min(started_cards.len());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for index in 0..first_row_end {
            if index > 0 {
                ui.add_space(gap);
            }
            let (title, description, duration, icon, fill, description_color) =
                started_cards[index];
            ui.allocate_ui(Vec2::new(card_width, 168.0), |ui| {
                if draw_started_card(
                    ui,
                    title,
                    description,
                    duration,
                    icon,
                    fill,
                    description_color,
                    mobile,
                )
                .clicked()
                {
                    if index == 0 {
                        app.page = ProjectPage::Tutorials;
                    } else {
                        app.create_dialog = true;
                    }
                }
            });
        }
    });
    if columns < started_cards.len() {
        let (title, description, duration, icon, fill, description_color) = started_cards[1];
        ui.add_space(gap);
        ui.allocate_ui(Vec2::new(card_width, 168.0), |ui| {
            if draw_started_card(
                ui,
                title,
                description,
                duration,
                icon,
                fill,
                description_color,
                mobile,
            )
            .clicked()
            {
                app.create_dialog = true;
            }
        });
    }
}

fn draw_upload_banner(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut MotionApp) {
    let palette = theme::palette();
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 88.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 16.0, palette.card);
    painter.rect_stroke(
        rect,
        16.0,
        egui::Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    let icon_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.left() + 34.0, rect.center().y),
        Vec2::splat(38.0),
    );
    painter.circle_filled(icon_rect.center(), 19.0, palette.surface);
    draw_upload_icon(
        &painter,
        egui::Rect::from_center_size(icon_rect.center(), Vec2::splat(18.0)),
        palette.text,
    );
    painter.text(
        egui::Pos2::new(rect.left() + 64.0, rect.center().y - 10.0),
        egui::Align2::LEFT_CENTER,
        "Upload XML file",
        theme::font_semibold(15.0),
        palette.text,
    );
    painter.text(
        egui::Pos2::new(rect.left() + 64.0, rect.center().y + 11.0),
        egui::Align2::LEFT_CENTER,
        "Import .xml or .json projects directly into your local workspace.",
        theme::font_regular(11.5),
        palette.text_muted,
    );
    let upload_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.right() - 50.0, rect.center().y),
        Vec2::new(82.0, 36.0),
    );
    let response = ui.interact(
        upload_rect,
        ui.make_persistent_id("library-upload-banner"),
        egui::Sense::click(),
    );
    painter.rect_filled(
        upload_rect,
        10.0,
        if response.hovered() {
            palette.accent_dark
        } else {
            palette.accent
        },
    );
    painter.text(
        upload_rect.center(),
        egui::Align2::CENTER_CENTER,
        "Upload",
        theme::font_semibold(13.0),
        palette.accent_text,
    );
    if response.clicked() {
        app.open_project(ctx);
    }
}

fn draw_projects_content(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut MotionApp) {
    let palette = theme::palette();
    let mobile = is_home_mobile_layout(ui.ctx().input(|input| input.content_rect().width()));
    ui.add_space(if mobile { 16.0 } else { 26.0 });
    draw_upload_banner(ui, ctx, app);
    #[cfg(not(target_arch = "wasm32"))]
    if active_session_path().exists() && ui.button("Open Shared").clicked() {
        app.open_shared_project(ctx);
    }
    ui.add_space(20.0);
    ui.horizontal_wrapped(|ui| {
        for (section, label) in [
            (LibrarySection::Projects, "Projects"),
            (LibrarySection::Templates, "Your Templates"),
            (LibrarySection::Elements, "Elements"),
        ] {
            let active = app.library_section == section;
            let button = egui::Button::new(
                RichText::new(label)
                    .font(if active {
                        theme::font_semibold(13.0)
                    } else {
                        theme::font_medium(13.0)
                    })
                    .color(if active {
                        palette.accent_text
                    } else {
                        palette.text_muted
                    }),
            )
            .fill(if active {
                palette.accent
            } else {
                palette.panel
            })
            .stroke(egui::Stroke::new(
                1.0,
                if active {
                    palette.accent
                } else {
                    palette.border
                },
            ))
            .corner_radius(10.0)
            .min_size(Vec2::new(82.0, 36.0));
            if ui.add(button).clicked() {
                app.library_section = section;
            }
        }
        ui.add_space(6.0);
        egui::ComboBox::from_id_salt("library-project-sort")
            .selected_text(
                RichText::new(match app.project_sort {
                    ProjectSort::Date => "Sort by Date",
                    ProjectSort::Name => "Sort by Name",
                    ProjectSort::Fps => "Sort by FPS",
                })
                .color(palette.text),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut app.project_sort, ProjectSort::Date, "Sort by Date");
                ui.selectable_value(&mut app.project_sort, ProjectSort::Name, "Sort by Name");
                ui.selectable_value(&mut app.project_sort, ProjectSort::Fps, "Sort by FPS");
            });
    });
    ui.add_space(12.0);
    match app.library_section {
        LibrarySection::Projects => {
            ui.label(
                RichText::new(format!("Your projects · {}", app.projects.len()))
                    .size(20.0)
                    .strong(),
            );
            ui.add_space(10.0);
            draw_project_grid(ui, ctx, app, false, None);
        }
        LibrarySection::Templates => {
            ui.label(RichText::new("Your templates").size(20.0).strong());
            ui.add_space(10.0);
            ui.label(
                RichText::new("No saved templates yet. Export a project as a reusable template.")
                    .color(palette.text_muted),
            );
        }
        LibrarySection::Elements => {
            ui.label(RichText::new("Your elements").size(20.0).strong());
            ui.add_space(10.0);
            ui.label(
                RichText::new("No elements yet. Create an element from the project dialog.")
                    .color(palette.text_muted),
            );
        }
    }
}

fn template_card(
    ui: &mut egui::Ui,
    label: &str,
    description: &str,
    color: Color32,
) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        15.0,
        if response.hovered() {
            palette.card_hover
        } else {
            palette.card
        },
    );
    painter.rect_filled(
        egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 92.0)),
        15.0,
        color,
    );
    painter.text(
        egui::Pos2::new(rect.left() + 16.0, rect.top() + 115.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(15.0),
        palette.text,
    );
    painter.text(
        egui::Pos2::new(rect.left() + 16.0, rect.top() + 136.0),
        egui::Align2::LEFT_CENTER,
        description,
        egui::FontId::proportional(11.5),
        palette.text_muted,
    );
    response
}

fn draw_templates_content(ui: &mut egui::Ui, app: &mut MotionApp) {
    let template_art = theme::palette().template_card_art;
    let mobile = is_home_mobile_layout(ui.ctx().input(|input| input.content_rect().width()));
    ui.add_space(if mobile { 16.0 } else { 26.0 });
    let _ = draw_section_header(ui, "Explore Templates", false);
    draw_template_circles(ui, mobile, &app.search_text);
    ui.add_space(20.0);
    let templates = [
        (
            "For You",
            "Curated presets picked for quick edits.",
            template_art[0],
        ),
        (
            "Romantic Anime",
            "Soft glows, warm tones, and slow camera drift.",
            template_art[1],
        ),
        (
            "Chibi",
            "Bouncy scale keyframes and playful shakes.",
            template_art[2],
        ),
        (
            "Car",
            "High-impact beat cuts and velocity ramps.",
            template_art[3],
        ),
        (
            "Velocity",
            "Crisp speed curves and flashes.",
            template_art[4],
        ),
        (
            "Typography",
            "Animated kinetic text and smooth wipes.",
            template_art[5],
        ),
    ];
    let query = app.search_text.trim().to_ascii_lowercase();
    let templates: Vec<_> = templates
        .into_iter()
        .filter(|(label, _, _)| query.is_empty() || label.to_ascii_lowercase().contains(&query))
        .collect();
    let (columns, gap, card_width) = project_grid_layout(ui.available_width(), mobile);
    for row_start in (0..templates.len()).step_by(columns) {
        let row_end = (row_start + columns).min(templates.len());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for index in row_start..row_end {
                if index > row_start {
                    ui.add_space(gap);
                }
                let (label, description, color) = templates[index];
                ui.allocate_ui(Vec2::new(card_width, 150.0), |ui| {
                    if template_card(ui, label, description, color).clicked() {
                        app.status = format!("Opened \"{label}\" templates");
                    }
                });
            }
        });
        if row_end < templates.len() {
            ui.add_space(gap);
        }
    }
}

fn tutorial_card(
    ui: &mut egui::Ui,
    title: &str,
    description: &str,
    color: Color32,
) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 136.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        15.0,
        if response.hovered() {
            palette.card_hover
        } else {
            palette.card
        },
    );
    painter.rect_filled(
        egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 72.0)),
        15.0,
        color,
    );
    painter.text(
        egui::Pos2::new(rect.left() + 16.0, rect.top() + 94.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(15.0),
        palette.text,
    );
    painter.text(
        egui::Pos2::new(rect.left() + 16.0, rect.top() + 116.0),
        egui::Align2::LEFT_CENTER,
        description,
        egui::FontId::proportional(11.5),
        palette.text_muted,
    );
    response
}

fn draw_tutorials_content(ui: &mut egui::Ui, app: &mut MotionApp) {
    let tutorial_art = theme::palette().tutorial_card_art;
    let mobile = is_home_mobile_layout(ui.ctx().input(|input| input.content_rect().width()));
    ui.add_space(if mobile { 16.0 } else { 26.0 });
    let _ = draw_section_header(ui, "Tutorials", false);
    let tutorials = [
        (
            "Getting Started - Part One",
            "Learn the basics of layers, shapes, and timeline.",
            tutorial_art[0],
        ),
        (
            "Getting Started - Part Two",
            "Keyframe curves, camera options, and focus blur.",
            tutorial_art[1],
        ),
        (
            "Smooth Transitions",
            "Combine Tiles, Motion Blur, and easing graphs.",
            tutorial_art[2],
        ),
    ];
    let (columns, gap, card_width) = started_grid_layout(ui.available_width(), mobile);
    for row_start in (0..tutorials.len()).step_by(columns) {
        let row_end = (row_start + columns).min(tutorials.len());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for index in row_start..row_end {
                if index > row_start {
                    ui.add_space(gap);
                }
                let (title, description, color) = tutorials[index];
                ui.allocate_ui(Vec2::new(card_width, 136.0), |ui| {
                    if tutorial_card(ui, title, description, color).clicked() {
                        app.status = format!("Opening {title}");
                    }
                });
            }
        });
        if row_end < tutorials.len() {
            ui.add_space(gap);
        }
    }
}

fn draw_settings_close_button(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.circle_filled(rect.center(), 18.0, palette.surface);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "✕",
        egui::FontId::proportional(17.0),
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

fn draw_settings_social_row(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(rect, 8.0, palette.surface_hover);
    }
    painter.text(
        egui::Pos2::new(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        palette.text,
    );
    painter.text(
        egui::Pos2::new(rect.right(), rect.center().y),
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
    let drawer_width = (content_rect.width() * 0.92).min(356.0);
    let drawer_size = Vec2::new(drawer_width, content_rect.height());
    let drawer_rect = egui::Rect::from_min_size(
        egui::Pos2::new(content_rect.right() - drawer_width, content_rect.top()),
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

                                    egui::Frame::new()
                                        .fill(palette.surface)
                                        .inner_margin(16.0)
                                        .corner_radius(18.0)
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 16.0;
                                            draw_settings_appearance(ui, &mut app.theme_mode);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("Low Quality Preview")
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
                                                    RichText::new("Default Layer Duration")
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
                                                        let duration_width =
                                                            if content_rect.width() <= 400.0 {
                                                                88.0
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

                                    for (label, toast) in [
                                        ("About", "ExoAlight Studio v1.1 (Responsive)"),
                                        (
                                            "Privacy Settings",
                                            "All projects stay locally on your device",
                                        ),
                                        ("Open Source Libraries", "Open Source Licenses"),
                                        ("Get Support", "Support center ready"),
                                    ] {
                                        if draw_settings_link_row(ui, label).clicked() {
                                            app.status = toast.to_owned();
                                        }
                                    }

                                    ui.label(
                                        RichText::new("Follow us")
                                            .size(12.0)
                                            .strong()
                                            .color(palette.text_muted),
                                    );
                                    egui::Frame::new()
                                        .fill(palette.surface)
                                        .inner_margin(egui::Margin {
                                            left: 16,
                                            right: 16,
                                            top: 6,
                                            bottom: 6,
                                        })
                                        .corner_radius(18.0)
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 0.0;
                                            for (label, toast) in [
                                                ("Twitter", "Opening Twitter"),
                                                ("Instagram", "Opening Instagram"),
                                                ("YouTube", "Opening YouTube"),
                                                ("TikTok", "Opening TikTok"),
                                            ] {
                                                if draw_settings_social_row(ui, label).clicked() {
                                                    app.status = toast.to_owned();
                                                }
                                            }
                                        });
                                });
                            });
                    });
            });
        });
    Some(drawer_response.response.rect)
}

fn draw_create_dialog(ctx: &egui::Context, app: &mut MotionApp) {
    if !app.create_dialog {
        return;
    }
    let palette = theme::palette();
    let content_rect = ctx.content_rect();
    let backdrop_response = egui::Area::new(egui::Id::unique("create-dialog-backdrop"))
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
    if backdrop_response.response.clicked() {
        app.create_dialog = false;
        return;
    }
    let mobile = is_home_mobile_layout(ctx.content_rect().width());
    let mut window = egui::Window::new("New Project")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(if mobile {
            Vec2::new(
                (ctx.content_rect().width() - 24.0).clamp(280.0, 460.0),
                500.0,
            )
        } else {
            Vec2::new(440.0, 460.0)
        });
    if mobile {
        window = window.anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -12.0));
    } else {
        window = window.anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO);
    }
    window.show(ctx, |ui| {
        ui.horizontal(|ui| {
            for (mode, label) in [
                (CreateMode::Project, "PROJECT"),
                (CreateMode::Element, "ELEMENT"),
            ] {
                let active = app.create_mode == mode;
                let button = egui::Button::new(RichText::new(label).strong().color(if active {
                    palette.accent_text
                } else {
                    palette.text_muted
                }))
                .fill(if active {
                    palette.accent
                } else {
                    palette.surface
                })
                .stroke(egui::Stroke::new(1.0, palette.border));
                if ui.add(button).clicked() {
                    app.create_mode = mode;
                    app.project_name = if mode == CreateMode::Element {
                        "New Element".to_owned()
                    } else {
                        "New Project".to_owned()
                    };
                }
            }
        });
        ui.add_space(12.0);
        ui.label(RichText::new("Name").strong());
        ui.add_sized(
            [ui.available_width(), 44.0],
            egui::TextEdit::singleline(&mut app.project_name)
                .text_color(palette.text)
                .hint_text(RichText::new("Project name").color(palette.text_dim)),
        );
        ui.add_space(12.0);
        ui.label(RichText::new("Aspect ratio").strong());
        ui.horizontal_wrapped(|ui| {
            for (ratio, label) in [
                (AspectRatio::Wide, "16:9"),
                (AspectRatio::Portrait, "9:16"),
                (AspectRatio::FourFive, "4:5"),
                (AspectRatio::Square, "1:1"),
                (AspectRatio::FourThree, "4:3"),
            ] {
                let active = app.aspect_ratio == ratio;
                if ui.selectable_label(active, label).clicked() {
                    app.aspect_ratio = ratio;
                    app.apply_aspect_ratio();
                }
            }
        });
        ui.add_space(12.0);
        egui::ComboBox::from_id_salt("create-resolution")
            .selected_text(
                RichText::new(match app.resolution {
                    720 => "720p (HD)",
                    2160 => "4K (UHD)",
                    _ => "1080p (FHD)",
                })
                .color(palette.text),
            )
            .show_ui(ui, |ui| {
                for (resolution, label) in [
                    (1080, "1080p (FHD)"),
                    (720, "720p (HD)"),
                    (2160, "4K (UHD)"),
                ] {
                    if ui
                        .selectable_value(&mut app.resolution, resolution, label)
                        .clicked()
                    {
                        app.apply_aspect_ratio();
                    }
                }
            });
        ui.label(
            RichText::new(format!("{} × {}", app.width, app.height))
                .small()
                .color(palette.text_muted),
        );
        ui.add_space(10.0);
        egui::ComboBox::from_id_salt("create-fps")
            .selected_text(RichText::new(format!("{} fps", app.fps)).color(palette.text))
            .show_ui(ui, |ui| {
                for fps in [24, 30, 60] {
                    ui.selectable_value(&mut app.fps, fps, format!("{fps} fps"));
                }
            });
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                app.create_dialog = false;
            }
            if ui
                .add_sized(
                    [150.0, 44.0],
                    egui::Button::new(
                        RichText::new(if app.create_mode == CreateMode::Element {
                            "CREATE ELEMENT"
                        } else {
                            "CREATE PROJECT"
                        })
                        .color(palette.accent_text),
                    )
                    .fill(palette.accent),
                )
                .clicked()
            {
                app.create_dialog = false;
                app.create_project(ctx);
            }
        });
    });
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
                    match page {
                        ProjectPage::Home => draw_home_content(ui, ctx, app),
                        ProjectPage::Projects => draw_projects_content(ui, ctx, app),
                        ProjectPage::Templates => draw_templates_content(ui, app),
                        ProjectPage::Tutorials => draw_tutorials_content(ui, app),
                        ProjectPage::Editor => {}
                    }
                    if !app.status.is_empty() {
                        ui.add_space(14.0);
                        ui.label(RichText::new(&app.status).color(theme::palette().accent));
                    }
                });
            });
        });
    });
}

fn responsive_editor_widths(editor_width: f32) -> EditorPanelWidths {
    if editor_width <= 900.0 {
        EditorPanelWidths {
            left_rail: 42.0,
            right_rail: 48.0,
            inspector_min: 244.0,
            inspector_max: 244.0,
            inspector_default: 244.0,
        }
    } else {
        EditorPanelWidths {
            left_rail: 48.0,
            right_rail: 56.0,
            inspector_min: 256.0,
            inspector_max: 310.0,
            inspector_default: (editor_width * 0.24).clamp(256.0, 310.0),
        }
    }
}

fn mobile_action_button(
    ui: &mut egui::Ui,
    icon: widgets::Icon,
    label: &str,
    active: bool,
) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(54.0, 48.0), egui::Sense::click());
    ui.painter().rect_filled(
        rect,
        7.0,
        if active {
            palette.accent.gamma_multiply(0.12)
        } else if response.hovered() {
            palette.surface_hover
        } else {
            Color32::TRANSPARENT
        },
    );
    widgets::paint_icon(
        ui.painter(),
        icon,
        egui::Rect::from_center_size(
            egui::Pos2::new(rect.center().x, rect.top() + 16.0),
            Vec2::splat(18.0),
        ),
        if active {
            palette.accent
        } else {
            palette.text_muted
        },
    );
    ui.painter().text(
        egui::Pos2::new(rect.center().x, rect.top() + 29.0),
        egui::Align2::CENTER_TOP,
        label,
        egui::FontId::proportional(8.5),
        if active {
            palette.accent
        } else {
            palette.text_muted
        },
    );
    response.on_hover_text(label)
}

fn update_inspector_selection(
    selected_layer: &Option<String>,
    previous_selection: &mut Option<String>,
    inspector_open: &mut bool,
    tab: &mut InspectorTab,
) {
    if selected_layer == previous_selection {
        return;
    }

    *previous_selection = selected_layer.clone();
    if selected_layer.is_some() {
        *inspector_open = true;
        *tab = InspectorTab::LayerActions;
    } else {
        *inspector_open = false;
    }
}

#[cfg(target_arch = "wasm32")]
use std::{cell::RefCell, rc::Rc};

#[cfg(target_arch = "wasm32")]
enum WebEvent {
    ProjectReady(Result<Project, String>),
    ProjectList(Result<serde_json::Value, String>),
    ProjectSaved {
        snapshot: Project,
        result: Result<(), String>,
    },
    RemoteProject(Result<Project, String>),
    Message(Result<String, String>),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(dead_code)]
enum LibrarySection {
    #[default]
    Projects,
    Templates,
    Elements,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(dead_code)]
enum ProjectSort {
    #[default]
    Date,
    Name,
    Fps,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum CreateMode {
    #[default]
    Project,
    Element,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum AspectRatio {
    #[default]
    Wide,
    Portrait,
    Square,
    FourFive,
    FourThree,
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
}

pub(crate) struct MotionApp {
    pub(crate) page: ProjectPage,
    pub(crate) editor: Option<EditorState>,
    pub(crate) project_name: String,
    width: u32,
    height: u32,
    fps: u32,
    resolution: u32,
    aspect_ratio: AspectRatio,
    create_mode: CreateMode,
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
    session_sync_enabled: bool,
    #[cfg(not(target_arch = "wasm32"))]
    session_file_modified: Option<std::time::SystemTime>,
    #[cfg(not(target_arch = "wasm32"))]
    next_session_poll: Instant,
    projects: Vec<serde_json::Value>,
    projects_loaded: bool,
    #[cfg(target_arch = "wasm32")]
    web_events: Rc<RefCell<Vec<WebEvent>>>,
    #[cfg(target_arch = "wasm32")]
    web_project_pending: bool,
    #[cfg(target_arch = "wasm32")]
    web_list_pending: bool,
    #[cfg(target_arch = "wasm32")]
    web_save_pending: bool,
    #[cfg(target_arch = "wasm32")]
    web_poll_pending: bool,
    #[cfg(target_arch = "wasm32")]
    next_web_poll: Instant,
}

impl Default for MotionApp {
    fn default() -> Self {
        Self {
            page: ProjectPage::Home,
            editor: None,
            project_name: "Untitled Project".to_owned(),
            width: 1920,
            height: 1080,
            fps: 30,
            resolution: 1080,
            aspect_ratio: AspectRatio::Wide,
            create_mode: CreateMode::Project,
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
            session_sync_enabled: false,
            #[cfg(not(target_arch = "wasm32"))]
            session_file_modified: None,
            #[cfg(not(target_arch = "wasm32"))]
            next_session_poll: Instant::now(),
            projects: Vec::new(),
            projects_loaded: false,
            #[cfg(target_arch = "wasm32")]
            web_events: Rc::new(RefCell::new(Vec::new())),
            #[cfg(target_arch = "wasm32")]
            web_project_pending: false,
            #[cfg(target_arch = "wasm32")]
            web_list_pending: false,
            #[cfg(target_arch = "wasm32")]
            web_save_pending: false,
            #[cfg(target_arch = "wasm32")]
            web_poll_pending: false,
            #[cfg(target_arch = "wasm32")]
            next_web_poll: Instant::now(),
        }
    }
}

impl MotionApp {
    fn apply_aspect_ratio(&mut self) {
        let (base_width, base_height) = match self.resolution {
            720 => (1280, 720),
            2160 => (3840, 2160),
            _ => (1920, 1080),
        };
        (self.width, self.height) = match self.aspect_ratio {
            AspectRatio::Wide => (base_width, base_height),
            AspectRatio::Portrait => (base_height, base_width),
            AspectRatio::Square => (base_height, base_height),
            AspectRatio::FourFive => ((base_height * 4 + 2) / 5, base_height),
            AspectRatio::FourThree => ((base_height * 4 + 1) / 3, base_height),
        };
    }

    fn filtered_projects(&self) -> Vec<serde_json::Value> {
        let query = self.search_text.trim().to_ascii_lowercase();
        let mut projects: Vec<_> = self
            .projects
            .iter()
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

    fn handle_project_card_action(&mut self, ctx: &egui::Context, action: ProjectCardAction) {
        match action {
            ProjectCardAction::Open(id) => self.open_library_project(ctx, &id),
            ProjectCardAction::Rename(id) => {
                self.status = format!("Rename for project {id} is not available yet");
            }
            ProjectCardAction::Duplicate(id) => {
                self.status = format!("Duplicate for project {id} is not available yet");
            }
            ProjectCardAction::Delete(id) => {
                self.status = format!("Delete for project {id} is not available yet");
            }
        }
    }

    fn install_project(
        &mut self,
        ctx: &egui::Context,
        project: Project,
        project_path: Option<PathBuf>,
        status: impl Into<String>,
    ) {
        self.project_name = project.title.clone();
        let mut editor = EditorState::new(project, project_path);
        load_image_previews(ctx, &mut editor);
        inspector::load_fill_previews(ctx, &mut editor);
        self.editor = Some(editor);
        self.inspector_selection = None;
        self.page = ProjectPage::Editor;
        self.status = status.into();
        self.session_sync_enabled = true;
        self.projects_loaded = false;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.session_file_modified = std::fs::metadata(active_session_path())
                .and_then(|metadata| metadata.modified())
                .ok();
        }
    }

    fn refresh_projects(&mut self, _ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            match crate::server::list_projects() {
                Ok(result) => {
                    self.projects = result["projects"].as_array().cloned().unwrap_or_default();
                    self.projects_loaded = true;
                }
                Err(error) => {
                    self.projects_loaded = true;
                    self.status = format!("Could not list projects: {error}");
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            if self.web_list_pending {
                return;
            }
            self.web_list_pending = true;
            let events = Rc::clone(&self.web_events);
            let ctx = _ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = crate::web::list_projects().await;
                events.borrow_mut().push(WebEvent::ProjectList(result));
                ctx.request_repaint();
            });
        }
    }

    fn open_library_project(&mut self, ctx: &egui::Context, id: &str) {
        #[cfg(not(target_arch = "wasm32"))]
        match crate::server::open_project_from_library(id) {
            Ok(project) => self.install_project(
                ctx,
                project,
                Some(active_session_path()),
                "Opened project from library",
            ),
            Err(error) => self.status = format!("Could not open project: {error}"),
        }
        #[cfg(target_arch = "wasm32")]
        {
            if self.web_project_pending {
                return;
            }
            self.web_project_pending = true;
            let events = Rc::clone(&self.web_events);
            let ctx = ctx.clone();
            let id = id.to_owned();
            wasm_bindgen_futures::spawn_local(async move {
                let result = crate::web::open_project(&id).await;
                events.borrow_mut().push(WebEvent::ProjectReady(result));
                ctx.request_repaint();
            });
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let system_theme = ctx.input(|input| input.raw.system_theme);
        theme::apply_mode(ctx, self.theme_mode, system_theme);
    }

    fn create_project(&mut self, ctx: &egui::Context) {
        let args = serde_json::json!({
            "title": self.project_name.trim(),
            "width": self.width,
            "height": self.height,
            "fps": self.fps.max(1)
        });
        #[cfg(not(target_arch = "wasm32"))]
        match crate::server::create_project(&args) {
            Ok(project) => self.install_project(
                ctx,
                project,
                Some(active_session_path()),
                "Blank shared project created",
            ),
            Err(error) => self.status = format!("Could not create project: {error}"),
        }
        #[cfg(target_arch = "wasm32")]
        {
            if self.web_project_pending {
                return;
            }
            self.web_project_pending = true;
            let events = Rc::clone(&self.web_events);
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = crate::web::create_project(&args).await;
                events.borrow_mut().push(WebEvent::ProjectReady(result));
                ctx.request_repaint();
            });
        }
        self.apply_theme(ctx);
    }

    fn open_shared_project(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        match crate::server::active_project() {
            Ok(project) => self.install_project(
                ctx,
                project,
                Some(active_session_path()),
                "Opened active shared project",
            ),
            Err(error) => self.status = format!("Could not open shared project: {error}"),
        }
        #[cfg(target_arch = "wasm32")]
        {
            if self.web_project_pending {
                return;
            }
            self.web_project_pending = true;
            let events = Rc::clone(&self.web_events);
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = crate::web::active_project().await;
                events.borrow_mut().push(WebEvent::ProjectReady(result));
                ctx.request_repaint();
            });
        }
    }

    fn open_project(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("ExoAlight project", &["exoalign", "json"])
                .pick_file()
            else {
                return;
            };
            match load_project(&path)
                .map_err(|error| error.to_string())
                .and_then(crate::server::import_project)
            {
                Ok(project) => self.install_project(
                    ctx,
                    project,
                    Some(path.clone()),
                    format!("Opened and shared {}", path.display()),
                ),
                Err(error) => self.status = format!("Open failed: {error}"),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            if self.web_project_pending {
                return;
            }
            self.web_project_pending = true;
            let events = Rc::clone(&self.web_events);
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = async {
                    let Some(file) = rfd::AsyncFileDialog::new()
                        .add_filter("ExoAlight project", &["exoalign", "json"])
                        .pick_file()
                        .await
                    else {
                        return Err("Project selection cancelled".to_owned());
                    };
                    let project = serde_json::from_slice(&file.read().await)
                        .map_err(|error| format!("Invalid project file: {error}"))?;
                    crate::web::import_project(project).await
                }
                .await;
                events.borrow_mut().push(WebEvent::ProjectReady(result));
                ctx.request_repaint();
            });
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn process_web_events(&mut self, ctx: &egui::Context) {
        let events = std::mem::take(&mut *self.web_events.borrow_mut());
        for event in events {
            match event {
                WebEvent::ProjectReady(result) => {
                    self.web_project_pending = false;
                    match result {
                        Ok(project) => {
                            self.install_project(ctx, project, None, "Opened shared project");
                            self.projects_loaded = false;
                        }
                        Err(error) => self.status = error,
                    }
                }
                WebEvent::ProjectList(result) => {
                    self.web_list_pending = false;
                    self.projects_loaded = true;
                    match result {
                        Ok(result) => {
                            self.projects =
                                result["projects"].as_array().cloned().unwrap_or_default();
                        }
                        Err(error) => self.status = format!("Could not list projects: {error}"),
                    }
                }
                WebEvent::ProjectSaved { snapshot, result } => {
                    self.web_save_pending = false;
                    self.next_web_poll = Instant::now() + std::time::Duration::from_secs(1);
                    match result {
                        Ok(()) => {
                            if let Some(editor) = &mut self.editor {
                                if editor.project == snapshot {
                                    editor.dirty = false;
                                }
                            }
                            self.status = "Synced with the shared project".to_owned();
                        }
                        Err(error) => {
                            self.status = format!("Could not sync shared project: {error}")
                        }
                    }
                }
                WebEvent::RemoteProject(result) => {
                    self.web_poll_pending = false;
                    self.next_web_poll = Instant::now() + std::time::Duration::from_secs(1);
                    match result {
                        Ok(project) => {
                            if self
                                .editor
                                .as_ref()
                                .is_some_and(|editor| !editor.dirty && editor.project != project)
                            {
                                self.install_project(
                                    ctx,
                                    project,
                                    None,
                                    "Loaded changes from the shared project",
                                );
                            }
                        }
                        Err(error) => {
                            self.status = format!("Could not refresh shared project: {error}")
                        }
                    }
                }
                WebEvent::Message(result) => match result {
                    Ok(message) => self.status = message,
                    Err(error) => self.status = error,
                },
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn sync_web_session(
        ctx: &egui::Context,
        state: &mut EditorState,
        events: &Rc<RefCell<Vec<WebEvent>>>,
        save_pending: &mut bool,
        poll_pending: &mut bool,
        next_poll: &mut Instant,
    ) {
        if state.dirty && !*save_pending && Instant::now() >= *next_poll {
            if let Err(error) = state.sync_project() {
                state.status = Some(format!("Could not prepare shared project: {error}"));
                *next_poll = Instant::now() + std::time::Duration::from_secs(2);
                return;
            }
            let snapshot = state.project.clone();
            *save_pending = true;
            *next_poll = Instant::now() + std::time::Duration::from_millis(500);
            let events = Rc::clone(events);
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = crate::web::save_project(&snapshot).await;
                events
                    .borrow_mut()
                    .push(WebEvent::ProjectSaved { snapshot, result });
                ctx.request_repaint();
            });
        } else if !state.dirty && !*poll_pending && !*save_pending && Instant::now() >= *next_poll {
            *poll_pending = true;
            *next_poll = Instant::now() + std::time::Duration::from_secs(1);
            let events = Rc::clone(events);
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = crate::web::active_project().await;
                events.borrow_mut().push(WebEvent::RemoteProject(result));
                ctx.request_repaint();
            });
        }
    }

    fn save_current(&mut self, save_as: bool, _ctx: &egui::Context) {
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
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = if !save_as {
                editor.project_path.clone()
            } else {
                None
            }
            .or_else(|| {
                rfd::FileDialog::new()
                    .set_file_name(format!("{}.exoalign", safe_filename(&self.project_name)))
                    .add_filter("ExoAlight project", &["exoalign"])
                    .save_file()
            });
            let Some(path) = path else {
                return;
            };
            match crate::server::store_project(&editor.project).and_then(|()| {
                save_project(&path, &editor.project).map_err(|error| error.to_string())
            }) {
                Ok(()) => {
                    editor.project_path = Some(path.clone());
                    editor.dirty = false;
                    self.status = format!("Saved {}", path.display());
                    if path == active_session_path() {
                        self.session_sync_enabled = true;
                        self.session_file_modified = std::fs::metadata(&path)
                            .and_then(|metadata| metadata.modified())
                            .ok();
                    }
                }
                Err(error) => self.status = format!("Save failed: {error}"),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            if save_as {
                let project = editor.project.clone();
                let file_name = format!("{}.exoalign", safe_filename(&self.project_name));
                let events = Rc::clone(&self.web_events);
                let ctx = _ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let result = crate::web::save_project_file(file_name, project)
                        .await
                        .map(|()| "Project exported".to_owned());
                    events.borrow_mut().push(WebEvent::Message(result));
                    ctx.request_repaint();
                });
            } else {
                self.save_to_session(_ctx);
            }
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
        #[cfg(not(target_arch = "wasm32"))]
        match crate::server::store_project(&editor.project) {
            Ok(()) => {
                editor.dirty = false;
                self.session_sync_enabled = true;
                self.session_file_modified = std::fs::metadata(active_session_path())
                    .and_then(|metadata| metadata.modified())
                    .ok();
                self.status = "Saved shared project".to_owned();
            }
            Err(error) => self.status = format!("Session save failed: {error}"),
        }
        #[cfg(target_arch = "wasm32")]
        {
            let snapshot = editor.project.clone();
            self.session_sync_enabled = true;
            self.web_save_pending = true;
            let events = Rc::clone(&self.web_events);
            let ctx = _ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = crate::web::save_project(&snapshot).await;
                events
                    .borrow_mut()
                    .push(WebEvent::ProjectSaved { snapshot, result });
                ctx.request_repaint();
            });
        }
    }

    fn home_ui(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context) {
        let palette = theme::palette();
        let settings_was_open = self.settings_open;
        let root_width = ctx.input(|input| input.content_rect().width());
        let mobile_layout = is_home_mobile_layout(root_width);
        let create_shortcut = ctx.input(|input| {
            input.key_pressed(egui::Key::N) && input.modifiers == egui::Modifiers::NONE
        });
        if create_shortcut
            && !ctx.egui_wants_keyboard_input()
            && !self.settings_open
            && !self.create_dialog
        {
            self.create_dialog = true;
        }
        let mut header_action = None;
        if mobile_layout {
            egui::Panel::top("library_header_mobile")
                .default_size(116.0)
                .size_range(116.0..=116.0)
                .resizable(false)
                .frame(
                    egui::Frame::NONE
                        .fill(palette.panel)
                        .inner_margin(egui::Margin {
                            left: CONTENT_SIDE_PADDING[2] as i8,
                            right: CONTENT_SIDE_PADDING[2] as i8,
                            top: 12,
                            bottom: 0,
                        }),
                )
                .show(root_ui, |ui| {
                    header_action =
                        draw_header(ui, &mut self.search_text, &mut self.settings_open, true);
                });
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
                    header_action =
                        draw_header(ui, &mut self.search_text, &mut self.settings_open, false);
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root_ui, |ui| {
                let area = ui.available_rect_before_wrap();
                ui.painter_at(area).rect_filled(area, 0.0, palette.outer);
                let available_width = ui.available_width();
                let content_height = ui.available_height() - if mobile_layout { 68.0 } else { 0.0 };
                ui.allocate_ui(Vec2::new(available_width, content_height), |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("library-content")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            draw_content(ui, ctx, self);
                        });
                });
                if mobile_layout {
                    ui.allocate_ui(Vec2::new(available_width, 68.0), |ui| {
                        draw_mobile_navigation(ui, &mut self.page, &mut self.create_dialog);
                    });
                }
            });
        if let Some(action) = header_action {
            match action {
                HeaderAction::OpenProject => self.open_project(ctx),
                HeaderAction::Settings => self.settings_open = true,
            }
        }
        let settings_just_opened = !settings_was_open && self.settings_open;
        draw_create_dialog(ctx, self);
        let _ = draw_settings_drawer(ctx, self, settings_just_opened);
    }

    fn editor_ui(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context, dt: f32) {
        let Some(state) = self.editor.as_mut() else {
            self.page = ProjectPage::Home;
            return;
        };
        let editor_width = root_ui.available_width();
        let mobile_layout = is_mobile_layout(editor_width);
        let editor_rect = ctx.content_rect();
        let editor_widths = responsive_editor_widths(editor_width);
        let compact_layout = editor_widths.left_rail < 48.0;
        let inspector_panel_id = if compact_layout {
            "inspector_panel_compact"
        } else {
            "inspector_panel_wide"
        };
        #[cfg(not(target_arch = "wasm32"))]
        sync_native_session(
            ctx,
            state,
            &mut self.session_sync_enabled,
            &mut self.session_file_modified,
            &mut self.next_session_poll,
            &mut self.status,
            &mut self.project_name,
        );
        #[cfg(target_arch = "wasm32")]
        Self::sync_web_session(
            ctx,
            state,
            &self.web_events,
            &mut self.web_save_pending,
            &mut self.web_poll_pending,
            &mut self.next_web_poll,
        );
        if self.session_sync_enabled {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        update_inspector_selection(
            &state.selected_layer,
            &mut self.inspector_selection,
            &mut state.inspector_open,
            &mut state.tab,
        );
        self.inspector_open = state.inspector_open;
        if !ctx.egui_wants_keyboard_input() {
            let (command, shift, undo, redo) = ctx.input(|input| {
                (
                    input.modifiers.command,
                    input.modifiers.shift,
                    input.key_pressed(egui::Key::Z),
                    input.key_pressed(egui::Key::Y),
                )
            });
            if command && undo {
                if shift {
                    state.redo();
                } else {
                    state.undo();
                }
            } else if command && redo {
                state.redo();
            }
        }
        let mut save_request: Option<bool> = None;
        let mut save_session_request = false;
        let status_message = if self.status.is_empty() {
            state.status.clone().unwrap_or_default()
        } else {
            self.status.clone()
        };
        if state.playing {
            state.playhead_sec += dt;
            if state.playhead_sec >= state.duration_sec {
                state.playhead_sec = if state.looping {
                    0.0
                } else {
                    state.duration_sec
                };
                state.playing = state.looping;
            }
        }
        if state.dirty {
            state.project.title = self.project_name.clone();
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
                    ui.spacing_mut().item_spacing.y = 7.0;
                    if widgets::icon_button(ui, widgets::Icon::Back, false, "Back to Projects")
                        .clicked()
                    {
                        self.page = ProjectPage::Projects;
                    }
                    ui.add_space(11.0);
                    if widgets::icon_button(ui, widgets::Icon::Mask, false, "Open Drawing Mode")
                        .clicked()
                    {
                        if state
                            .selected()
                            .is_some_and(|layer| layer.kind == state::LayerKind::Drawing)
                        {
                            state.tab = InspectorTab::Drawing;
                            state.inspector_open = true;
                            state.draw_tool = state::DrawTool::Brush;
                        } else {
                            state.status = Some("Select or add a drawing layer first".to_owned());
                        }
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
                    if widgets::icon_button(ui, widgets::Icon::Layers, false, "Layer Menu")
                        .clicked()
                        && state.selected_layer.is_some()
                    {
                        state.tab = InspectorTab::LayerActions;
                        state.inspector_open = true;
                        self.inspector_open = true;
                    }
                    if widgets::icon_button(
                        ui,
                        widgets::Icon::CameraFilled,
                        state.camera_view,
                        "Toggle Camera View",
                    )
                    .clicked()
                    {
                        state.camera_view = !state.camera_view;
                    }
                    let (zoom_in, zoom_out) = widgets::zoom_pill(ui, state.zoom_pct);
                    if zoom_in {
                        state.zoom_pct = state.zoom_pct.saturating_add(10).min(100);
                    }
                    if zoom_out {
                        state.zoom_pct = state.zoom_pct.saturating_sub(10).max(50);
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
                        self.status = "Add Keyframe".to_owned();
                    }
                    ui.add_enabled_ui(false, |ui| {
                        widgets::icon_button(ui, widgets::Icon::Curve, false, "Curve editor")
                    });
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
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
                .frame(egui::Frame::NONE.fill(theme::palette().panel))
                .resizable(false)
                .show(root_ui, |ui| {
                    ui.add_space(6.0);
                    if widgets::icon_button(ui, widgets::Icon::Close, false, "Toggle inspector")
                        .clicked()
                    {
                        state.inspector_open =
                            state.selected_layer.is_some() && !state.inspector_open;
                        self.inspector_open = state.inspector_open;
                    }
                    if state.selected_layer.is_some()
                        && widgets::tab_button(
                            ui,
                            widgets::Icon::Layers,
                            "Layer",
                            state.tab == InspectorTab::LayerActions,
                        )
                        .clicked()
                    {
                        state.tab = InspectorTab::LayerActions;
                        state.inspector_open = true;
                        self.inspector_open = true;
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                        widgets::paint_icon(
                            ui.painter(),
                            widgets::Icon::Brand,
                            rect.shrink(8.0),
                            theme::palette().accent,
                        );
                    });
                });
        } else {
            egui::Panel::top("mobile_editor_actions")
                .default_size(54.0)
                .size_range(54.0..=54.0)
                .resizable(false)
                .frame(
                    egui::Frame::NONE
                        .fill(theme::palette().panel)
                        .inner_margin(egui::Margin::symmetric(4, 3)),
                )
                .show(root_ui, |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("mobile-editor-actions")
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal_centered(|ui| {
                                if mobile_action_button(ui, widgets::Icon::Back, "Projects", false)
                                    .clicked()
                                {
                                    self.page = ProjectPage::Projects;
                                }
                                if mobile_action_button(
                                    ui,
                                    widgets::Icon::Mask,
                                    "Draw",
                                    state.tab == InspectorTab::Drawing,
                                )
                                .clicked()
                                {
                                    if state.selected().is_some_and(|layer| {
                                        layer.kind == state::LayerKind::Drawing
                                    }) {
                                        state.tab = InspectorTab::Drawing;
                                        state.inspector_open = true;
                                        state.draw_tool = state::DrawTool::Brush;
                                    } else {
                                        state.status =
                                            Some("Select or add a drawing layer first".to_owned());
                                    }
                                }
                                if mobile_action_button(
                                    ui,
                                    widgets::Icon::Grid,
                                    "Grid",
                                    state.show_grid,
                                )
                                .clicked()
                                {
                                    state.show_grid = !state.show_grid;
                                }
                                if mobile_action_button(
                                    ui,
                                    widgets::Icon::Layers,
                                    "Layers",
                                    self.inspector_open && state.inspector_open,
                                )
                                .clicked()
                                {
                                    state.tab = if state.selected_layer.is_some() {
                                        InspectorTab::LayerActions
                                    } else {
                                        InspectorTab::Add
                                    };
                                    state.inspector_open = true;
                                    self.inspector_open = true;
                                }
                                if mobile_action_button(
                                    ui,
                                    widgets::Icon::CameraFilled,
                                    "Camera",
                                    state.camera_view,
                                )
                                .clicked()
                                {
                                    state.camera_view = !state.camera_view;
                                }
                                if mobile_action_button(ui, widgets::Icon::Search, "Zoom +", false)
                                    .clicked()
                                {
                                    state.zoom_pct = state.zoom_pct.saturating_add(10).min(100);
                                }
                                if mobile_action_button(ui, widgets::Icon::Search, "Zoom −", false)
                                    .clicked()
                                {
                                    state.zoom_pct = state.zoom_pct.saturating_sub(10).max(50);
                                }
                                let can_undo = !state.undo_stack.is_empty();
                                if ui
                                    .add_enabled_ui(can_undo, |ui| {
                                        mobile_action_button(ui, widgets::Icon::Undo, "Undo", false)
                                    })
                                    .inner
                                    .clicked()
                                {
                                    state.undo();
                                }
                                let can_redo = !state.redo_stack.is_empty();
                                if ui
                                    .add_enabled_ui(can_redo, |ui| {
                                        mobile_action_button(ui, widgets::Icon::Redo, "Redo", false)
                                    })
                                    .inner
                                    .clicked()
                                {
                                    state.redo();
                                }
                                if mobile_action_button(
                                    ui,
                                    widgets::Icon::Keyframe,
                                    "Keyframe",
                                    false,
                                )
                                .clicked()
                                {
                                    self.status = "Add Keyframe".to_owned();
                                }
                                if mobile_action_button(
                                    ui,
                                    widgets::Icon::PlayOutline,
                                    if state.playing { "Pause" } else { "Play" },
                                    state.playing,
                                )
                                .clicked()
                                {
                                    state.playing = !state.playing;
                                }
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
                    .fill(theme::palette().panel)
                    .inner_margin(egui::Margin::symmetric(14, 0)),
            )
            .show(root_ui, |ui| {
                let palette = theme::palette();
                ui.horizontal_centered(|ui| {
                    let title_response = ui.add(
                        egui::TextEdit::singleline(&mut self.project_name)
                            .desired_width(if mobile_layout { 86.0 } else { 150.0 })
                            .font(egui::FontId::proportional(13.5))
                            .text_color(palette.text)
                            .margin(Vec2::ZERO)
                            .frame(egui::Frame::NONE),
                    );
                    if title_response.changed() {
                        state.project.title = self.project_name.clone();
                        state.dirty = true;
                    }
                    if title_response.has_focus() {
                        ui.painter().line_segment(
                            [
                                title_response.rect.left_bottom(),
                                title_response.rect.right_bottom(),
                            ],
                            egui::Stroke::new(1.0, palette.accent),
                        );
                    }
                    let mut selected_name = state.selected().map_or_else(
                        || "No layer selected".to_owned(),
                        |layer| layer.name.clone(),
                    );
                    if mobile_layout && selected_name.chars().count() > 12 {
                        selected_name =
                            format!("{}…", selected_name.chars().take(11).collect::<String>());
                    }
                    ui.scope(|ui| {
                        ui.spacing_mut().button_padding = Vec2::new(8.0, 2.0);
                        ui.add(
                            egui::Button::new(
                                RichText::new(selected_name)
                                    .font(egui::FontId::proportional(10.5))
                                    .strong()
                                    .color(palette.accent),
                            )
                            .fill(theme::palette().accent_soft)
                            .stroke(egui::Stroke::new(1.0, theme::palette().accent_soft))
                            .corner_radius(egui::CornerRadius::same(12))
                            .min_size(Vec2::ZERO)
                            .sense(egui::Sense::hover()),
                        );
                    });
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let export_response =
                                widgets::icon_button(ui, widgets::Icon::Export, false, "Export");
                            if export_response.clicked() {
                                match viewport::export_svg(state) {
                                    Ok(svg) => {
                                        #[cfg(not(target_arch = "wasm32"))]
                                        if let Some(path) = rfd::FileDialog::new()
                                            .set_file_name(format!(
                                                "{}.svg",
                                                safe_filename(&self.project_name)
                                            ))
                                            .add_filter("SVG image", &["svg"])
                                            .save_file()
                                        {
                                            match std::fs::write(&path, svg) {
                                                Ok(()) => {
                                                    self.status =
                                                        format!("Exported {}", path.display())
                                                }
                                                Err(error) => {
                                                    self.status = format!("Export failed: {error}")
                                                }
                                            }
                                        }
                                        #[cfg(target_arch = "wasm32")]
                                        {
                                            let file_name = format!(
                                                "{}.svg",
                                                safe_filename(&self.project_name)
                                            );
                                            let events = Rc::clone(&self.web_events);
                                            let ctx = ctx.clone();
                                            wasm_bindgen_futures::spawn_local(async move {
                                                let result = async {
                                                    let Some(file) = rfd::AsyncFileDialog::new()
                                                        .set_file_name(&file_name)
                                                        .add_filter("SVG image", &["svg"])
                                                        .save_file()
                                                        .await
                                                    else {
                                                        return Err(
                                                            "SVG export cancelled".to_owned()
                                                        );
                                                    };
                                                    file.write(svg.as_bytes())
                                                        .await
                                                        .map_err(|error| error.to_string())
                                                        .map(|()| "SVG exported".to_owned())
                                                }
                                                .await;
                                                events.borrow_mut().push(WebEvent::Message(result));
                                                ctx.request_repaint();
                                            });
                                        }
                                    }
                                    Err(error) => self.status = format!("Export failed: {error}"),
                                }
                            }
                            let settings_response = widgets::icon_button(
                                ui,
                                widgets::Icon::Settings,
                                false,
                                "Settings",
                            );
                            egui::Popup::menu(&settings_response).show(|ui| {
                                ui.label(RichText::new("Settings").strong());
                                ui.separator();
                                if ui.button("Save").clicked() {
                                    save_request = Some(false);
                                    ui.close();
                                }
                                if ui.button("Save as…").clicked() {
                                    save_request = Some(true);
                                    ui.close();
                                }
                                if ui.button("Save to session").clicked() {
                                    save_session_request = true;
                                    ui.close();
                                }
                                if !status_message.is_empty() {
                                    ui.separator();
                                    ui.label(
                                        RichText::new(status_message.clone())
                                            .small()
                                            .color(palette.text_muted),
                                    );
                                }
                            });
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

        let timeline_range = if mobile_layout {
            150.0..=250.0
        } else {
            190.0..=268.0
        };
        let timeline_min = if mobile_layout { 150.0 } else { 190.0 };
        let timeline_max = if mobile_layout { 250.0 } else { 268.0 };
        egui::Panel::bottom("timeline_panel")
            .default_size((root_ui.available_height() * 0.32).clamp(timeline_min, timeline_max))
            .size_range(timeline_range)
            .resizable(true)
            .show(root_ui, |ui| timeline::draw(ui, state));

        egui::CentralPanel::default().show(root_ui, |ui| viewport::draw(ui, state));
        if mobile_layout && self.inspector_open && state.inspector_open {
            let drawer_width = editor_rect.width().min(480.0);
            let drawer_height = (editor_rect.height() * 0.76).clamp(240.0, 620.0);
            egui::Window::new("Mobile inspector")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .fixed_size(Vec2::new(drawer_width, drawer_height))
                .anchor(egui::Align2::CENTER_BOTTOM, Vec2::ZERO)
                .frame(
                    egui::Frame::new()
                        .fill(theme::palette().panel)
                        .stroke(egui::Stroke::new(1.0, theme::palette().border))
                        .inner_margin(egui::Margin::ZERO),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_sized([72.0, 40.0], egui::Button::new("Done"))
                                .clicked()
                            {
                                state.inspector_open = false;
                                self.inspector_open = false;
                            }
                        });
                    });
                    inspector::draw(ui, state);
                });
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.session_sync_enabled && state.dirty {
            let path = active_session_path();
            match state
                .sync_project()
                .and_then(|()| crate::server::store_project(&state.project))
            {
                Ok(()) => {
                    state.dirty = false;
                    self.session_file_modified = std::fs::metadata(&path)
                        .and_then(|metadata| metadata.modified())
                        .ok();
                    state.status = Some("Synced to shared web/MCP session".to_owned());
                }
                Err(error) => {
                    state.status = Some(format!("Could not sync shared session: {error}"));
                }
            }
        }
        if state.playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        if let Some(save_as) = save_request {
            self.save_current(save_as, ctx);
        }
        if save_session_request {
            self.save_to_session(ctx);
        }
    }
}

impl eframe::App for MotionApp {
    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();
        let now = Instant::now();
        let dt = now.duration_since(self.previous_frame).as_secs_f32();
        self.previous_frame = now;
        #[cfg(target_arch = "wasm32")]
        self.process_web_events(&ctx);
        #[cfg(target_arch = "wasm32")]
        if self.web_list_pending {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if self.page != ProjectPage::Editor && !self.projects_loaded {
            self.refresh_projects(&ctx);
        }
        self.apply_theme(&ctx);
        if self.page == ProjectPage::Editor && self.editor.is_some() {
            self.editor_ui(root_ui, &ctx, dt);
        } else {
            self.home_ui(root_ui, &ctx);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn sync_native_session(
    ctx: &egui::Context,
    state: &mut EditorState,
    sync_enabled: &mut bool,
    session_file_modified: &mut Option<std::time::SystemTime>,
    next_session_poll: &mut Instant,
    status: &mut String,
    project_name: &mut String,
) {
    let now = Instant::now();
    if !*sync_enabled || *next_session_poll > now {
        return;
    }
    *next_session_poll = now + std::time::Duration::from_secs(1);
    let path = active_session_path();
    let modified = match std::fs::metadata(&path).and_then(|metadata| metadata.modified()) {
        Ok(modified) => modified,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            *status = format!("Could not check shared session: {error}");
            return;
        }
    };
    if *session_file_modified == Some(modified) || state.dirty {
        return;
    }
    match load_project(&path) {
        Ok(project) if project != state.project => {
            *project_name = project.title.clone();
            let mut replacement = EditorState::new(project, None);
            load_image_previews(ctx, &mut replacement);
            inspector::load_fill_previews(ctx, &mut replacement);
            *state = replacement;
            *session_file_modified = Some(modified);
            *status = "Loaded changes from shared web/MCP session".to_owned();
        }
        Ok(_) => *session_file_modified = Some(modified),
        Err(error) => *status = format!("Could not load shared session: {error}"),
    }
}

fn load_image_previews(ctx: &egui::Context, editor: &mut EditorState) {
    for layer in &editor.layers {
        let Some(source) = layer.source.as_deref() else {
            continue;
        };
        let loaded = if source.starts_with("data:image/") {
            let Some((header, payload)) = source.split_once(',') else {
                editor.status = Some(format!(
                    "Could not load preview {source}: malformed data URL"
                ));
                continue;
            };
            if !header.ends_with(";base64") {
                editor.status = Some(format!(
                    "Could not load preview {source}: unsupported data URL"
                ));
                continue;
            }

            use base64::Engine;
            base64::engine::general_purpose::STANDARD
                .decode(payload)
                .map_err(|error| error.to_string())
                .and_then(|bytes| {
                    image::load_from_memory(&bytes).map_err(|error| error.to_string())
                })
        } else {
            let path = PathBuf::from(source);
            if !is_image(&path) {
                continue;
            }
            image::open(&path).map_err(|error| error.to_string())
        };
        match loaded {
            Ok(image) => {
                let dimensions = [image.width(), image.height()];
                let rgba = image.to_rgba8();
                let color_image = egui::ColorImage::from_rgba_unmultiplied(
                    [dimensions[0] as usize, dimensions[1] as usize],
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
                editor.status = Some(format!("Could not load preview {source}: {error}"));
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

#[cfg(not(target_arch = "wasm32"))]
fn active_session_path() -> PathBuf {
    std::env::var_os("EXOALIGHT_PROJECT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("exoalight-active-project.json"))
}

fn safe_filename(name: &str) -> String {
    let filename: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect();
    if filename.trim_matches('_').is_empty() {
        "untitled".to_owned()
    } else {
        filename
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn run_native() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("ExoAlight")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([640.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "ExoAlight",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::<MotionApp>::default())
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
        assert_eq!(compact.left_rail, 42.0);
        assert_eq!(compact.right_rail, 48.0);
        assert_eq!(compact.inspector_default, 244.0);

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
        assert!(remaining_width >= 300.0);
        assert!(layout.inspector_default >= 208.0);
    }

    #[test]
    fn selecting_a_layer_opens_inspector_but_preserves_manual_close() {
        let mut previous = None;
        let mut selected = Some("layer-1".to_owned());
        let mut inspector_open = false;
        let mut tab = InspectorTab::Effects;

        update_inspector_selection(&selected, &mut previous, &mut inspector_open, &mut tab);
        assert!(inspector_open);
        assert_eq!(tab, InspectorTab::LayerActions);

        inspector_open = false;
        update_inspector_selection(&selected, &mut previous, &mut inspector_open, &mut tab);
        assert!(!inspector_open);

        selected = Some("layer-2".to_owned());
        update_inspector_selection(&selected, &mut previous, &mut inspector_open, &mut tab);
        assert!(inspector_open);

        selected = None;
        update_inspector_selection(&selected, &mut previous, &mut inspector_open, &mut tab);
        assert!(!inspector_open);
    }

    #[test]
    fn settings_drawer_stays_pinned_to_the_right_after_resizing() {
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
            let expected_width = (expected_rect.width() * 0.92).min(356.0);
            assert!(
                (actual_rect.right() - expected_rect.right()).abs() < 0.5,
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
