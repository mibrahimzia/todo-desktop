#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use egui::{
    Align, Color32, CursorIcon, FontId, Frame, Id, Layout, Margin, Painter, Pos2, Rect, Rounding,
    Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

// ============================================================================
// Data Models & Persistence
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum LayoutMode {
    List,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum DensityMode {
    Compact,
    Detailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum ThemeMode {
    Dark,
    Light,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Task {
    id: u64,
    title: String,
    description: String,
    tag: String,
    completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ExportTaskItem {
    title: String,
    description: String,
    tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AppData {
    tasks: Vec<Task>,
    tags: Vec<String>,
    next_id: u64,
    layout: LayoutMode,
    density: DensityMode,
    theme: ThemeMode,
    show_completed_in_main: bool,
    completed_section_open: bool,
    bg_path: Option<String>,
    bg_align_x: f32,
    bg_align_y: f32,
    bg_dim: f32,
    #[serde(default = "default_update_url")]
    update_manifest_url: String,
}

fn default_update_url() -> String {
    "https://api.github.com/repos/mibrahimzia/todo-desktop/releases/latest".to_string()
}

impl Default for AppData {
    fn default() -> Self {
        Self {
            tasks: vec![
                Task {
                    id: 1,
                    title: "Review quarterly roadmap".into(),
                    description: "Finalize deliverables and confirm sprint priorities.".into(),
                    tag: "Work".into(),
                    completed: false,
                },
                Task {
                    id: 2,
                    title: "Submit assignment draft".into(),
                    description: "Proofread section 3 and export clean PDF.".into(),
                    tag: "School".into(),
                    completed: false,
                },
                Task {
                    id: 3,
                    title: "Backup workspace notes".into(),
                    description: "Sync local vault before Friday.".into(),
                    tag: "Personal".into(),
                    completed: true,
                },
            ],
            tags: vec![
                "Work".into(),
                "School".into(),
                "Personal".into(),
                "Priority".into(),
            ],
            next_id: 4,
            layout: LayoutMode::List,
            density: DensityMode::Detailed,
            theme: ThemeMode::Dark,
            show_completed_in_main: false,
            completed_section_open: false,
            bg_path: None,
            bg_align_x: 0.5,
            bg_align_y: 0.5,
            bg_dim: 0.35,
            update_manifest_url: default_update_url(),
        }
    }
}

fn data_file_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let base = PathBuf::from(appdata);
        let dir = base.join("TODO");
        let _ = std::fs::create_dir_all(&dir);
        let target = dir.join("data.json");
        // Migrate existing data from ObsidianCheck if present
        if !target.exists() {
            let legacy = base.join("ObsidianCheck").join("data.json");
            if legacy.exists() {
                let _ = std::fs::copy(&legacy, &target);
            }
        }
        return target;
    }
    PathBuf::from("todo_data.json")
}

fn load_data() -> AppData {
    let path = data_file_path();
    if let Ok(content) = std::fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<AppData>(&content) {
            return parsed;
        }
    }
    AppData::default()
}

fn save_data(data: &AppData) {
    let path = data_file_path();
    if let Ok(json) = serde_json::to_string_pretty(data) {
        let _ = std::fs::write(path, json);
    }
}

fn build_export_json(tasks: &[Task]) -> Result<String, serde_json::Error> {
    let items: Vec<ExportTaskItem> = tasks
        .iter()
        .map(|t| ExportTaskItem {
            title: t.title.clone(),
            description: t.description.clone(),
            tag: t.tag.clone(),
        })
        .collect();
    serde_json::to_string_pretty(&items)
}

// ============================================================================
// Brand Logo & Window Icon
// ============================================================================

fn load_brand_logo() -> image::RgbaImage {
    image::load_from_memory(include_bytes!("../assets/logo.png"))
        .expect("embedded brand logo must be a valid PNG")
        .to_rgba8()
}

fn draw_brand_logo(painter: &Painter, rect: Rect, primary: Color32, accent: Color32) {
    let w = rect.width();
    let h = rect.height();
    let p = |x: f32, y: f32| Pos2::new(rect.left() + x * w, rect.top() + y * h);
    let stroke = |color| Stroke::new((w * 0.1).max(1.4), color);

    let top_t = [
        p(0.01, 0.03),
        p(0.47, 0.03),
        p(0.47, 0.12),
        p(0.30, 0.12),
        p(0.30, 0.54),
        p(0.18, 0.54),
        p(0.18, 0.12),
        p(0.01, 0.12),
    ];
    painter.add(egui::Shape::closed_line(top_t.to_vec(), stroke(primary)));

    let upper_b = [
        p(0.30, 0.54),
        p(0.30, 0.04),
        p(0.72, 0.04),
        p(0.87, 0.08),
        p(0.96, 0.19),
        p(0.96, 0.29),
        p(0.91, 0.39),
        p(0.80, 0.47),
        p(0.72, 0.49),
        p(0.30, 0.49),
    ];
    painter.add(egui::Shape::line(upper_b.to_vec(), stroke(primary)));
    let upper_b_hole = [
        p(0.68, 0.12),
        p(0.76, 0.12),
        p(0.84, 0.15),
        p(0.88, 0.21),
        p(0.88, 0.28),
        p(0.84, 0.34),
        p(0.76, 0.37),
        p(0.68, 0.37),
    ];
    painter.add(egui::Shape::closed_line(
        upper_b_hole.to_vec(),
        stroke(primary),
    ));

    let lower_b = [
        p(0.30, 0.53),
        p(0.72, 0.53),
        p(0.88, 0.57),
        p(0.96, 0.67),
        p(0.96, 0.79),
        p(0.91, 0.89),
        p(0.79, 0.96),
        p(0.72, 0.97),
        p(0.30, 0.97),
    ];
    painter.add(egui::Shape::line(lower_b.to_vec(), stroke(primary)));

    let lower_c = [
        p(0.57, 0.54),
        p(0.27, 0.54),
        p(0.13, 0.58),
        p(0.05, 0.67),
        p(0.02, 0.77),
        p(0.05, 0.88),
        p(0.14, 0.96),
        p(0.27, 0.98),
        p(0.70, 0.98),
    ];
    painter.add(egui::Shape::line(lower_c.to_vec(), stroke(accent)));
}

fn generate_window_icon() -> egui::IconData {
    let logo = image::imageops::resize(
        &load_brand_logo(),
        56,
        56,
        image::imageops::FilterType::Lanczos3,
    );
    let mut icon = image::RgbaImage::from_pixel(64, 64, image::Rgba([24, 26, 30, 255]));
    image::imageops::overlay(&mut icon, &logo, 4, 4);
    egui::IconData {
        rgba: icon.into_raw(),
        width: 64,
        height: 64,
    }
}

// ============================================================================
// Obsidian-Inspired Minimalist Palette
// ============================================================================

struct Palette {
    bg: Color32,
    surface: Color32,
    surface_solid: Color32,
    surface_hover: Color32,
    border: Color32,
    text: Color32,
    text_muted: Color32,
    win_blue: Color32,
    cyan: Color32,
    tag_bg: Color32,
    tag_text: Color32,
    input_bg: Color32,
}

impl Palette {
    fn from_theme(theme: ThemeMode, has_bg: bool) -> Self {
        match theme {
            ThemeMode::Dark => Self {
                bg: Color32::from_rgb(22, 23, 26),
                surface: if has_bg {
                    Color32::from_rgba_unmultiplied(30, 32, 36, 226)
                } else {
                    Color32::from_rgb(33, 35, 40)
                },
                surface_solid: Color32::from_rgb(30, 32, 36),
                surface_hover: if has_bg {
                    Color32::from_rgba_unmultiplied(40, 43, 49, 238)
                } else {
                    Color32::from_rgb(42, 44, 51)
                },
                border: Color32::from_rgb(56, 60, 69),
                text: Color32::from_rgb(236, 238, 241),
                text_muted: Color32::from_rgb(146, 152, 163),
                win_blue: Color32::from_rgb(0, 120, 212),
                cyan: Color32::from_rgb(34, 211, 238),
                tag_bg: Color32::from_rgba_unmultiplied(0, 120, 212, 38),
                tag_text: Color32::from_rgb(110, 218, 245),
                input_bg: Color32::from_rgb(24, 26, 30),
            },
            ThemeMode::Light => Self {
                bg: Color32::from_rgb(245, 246, 248),
                surface: if has_bg {
                    Color32::from_rgba_unmultiplied(250, 251, 253, 232)
                } else {
                    Color32::from_rgb(255, 255, 255)
                },
                surface_solid: Color32::from_rgb(252, 252, 253),
                surface_hover: if has_bg {
                    Color32::from_rgba_unmultiplied(240, 243, 247, 242)
                } else {
                    Color32::from_rgb(241, 243, 246)
                },
                border: Color32::from_rgb(208, 214, 222),
                text: Color32::from_rgb(28, 31, 36),
                text_muted: Color32::from_rgb(100, 108, 120),
                win_blue: Color32::from_rgb(0, 120, 212),
                cyan: Color32::from_rgb(6, 152, 178),
                tag_bg: Color32::from_rgba_unmultiplied(0, 120, 212, 22),
                tag_text: Color32::from_rgb(0, 102, 184),
                input_bg: Color32::from_rgb(246, 248, 250),
            },
        }
    }
}

// ============================================================================
// Crisp Minimalist Vector Icons (Zero Emojis)
// ============================================================================

#[derive(Clone, Copy)]
enum Icon {
    List,
    Grid,
    Compact,
    Detailed,
    Sun,
    Moon,
    Settings,
    Send,
    Trash,
    Edit,
    ChevronRight,
    ChevronDown,
    Check,
    Lock,
}

fn draw_icon(painter: &Painter, center: Pos2, size: f32, icon: Icon, color: Color32) {
    let r = size * 0.5;
    let s = Stroke::new(1.5, color);
    match icon {
        Icon::List => {
            for dy in [-0.55, 0.0, 0.55] {
                let y = center.y + dy * r;
                painter.circle_filled(Pos2::new(center.x - r * 0.72, y), 1.3, color);
                painter.line_segment(
                    [
                        Pos2::new(center.x - r * 0.3, y),
                        Pos2::new(center.x + r * 0.85, y),
                    ],
                    s,
                );
            }
        }
        Icon::Grid => {
            let box_sz = r * 0.78;
            let gap = r * 0.18;
            for &(dx, dy) in &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let min = Pos2::new(
                    center.x + if dx < 0.0 { -gap - box_sz } else { gap },
                    center.y + if dy < 0.0 { -gap - box_sz } else { gap },
                );
                painter.rect_stroke(
                    Rect::from_min_size(min, Vec2::splat(box_sz)),
                    Rounding::same(2.0),
                    s,
                );
            }
        }
        Icon::Compact => {
            for dy in [-0.5, 0.0, 0.5] {
                let y = center.y + dy * r;
                painter.line_segment(
                    [
                        Pos2::new(center.x - r * 0.8, y),
                        Pos2::new(center.x + r * 0.8, y),
                    ],
                    s,
                );
            }
        }
        Icon::Detailed => {
            let top = Rect::from_min_max(
                Pos2::new(center.x - r * 0.82, center.y - r * 0.78),
                Pos2::new(center.x + r * 0.82, center.y - r * 0.1),
            );
            painter.rect_stroke(top, Rounding::same(2.0), s);
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.82, center.y + r * 0.32),
                    Pos2::new(center.x + r * 0.82, center.y + r * 0.32),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.82, center.y + r * 0.72),
                    Pos2::new(center.x + r * 0.3, center.y + r * 0.72),
                ],
                s,
            );
        }
        Icon::Sun => {
            painter.circle_stroke(center, r * 0.42, s);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (sin, cos) = ang.sin_cos();
                painter.line_segment(
                    [
                        Pos2::new(center.x + cos * r * 0.68, center.y + sin * r * 0.68),
                        Pos2::new(center.x + cos * r * 0.95, center.y + sin * r * 0.95),
                    ],
                    s,
                );
            }
        }
        Icon::Moon => {
            let mut pts: Vec<Pos2> = Vec::with_capacity(30);
            let outer_r = r * 0.82;
            let start_ang = -1.15f32;
            let end_ang = 2.65f32;
            let steps = 16;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let a = start_ang + t * (end_ang - start_ang);
                pts.push(Pos2::new(
                    center.x + a.cos() * outer_r,
                    center.y + a.sin() * outer_r,
                ));
            }
            let inner_center = Pos2::new(center.x + r * 0.38, center.y - r * 0.28);
            let inner_r = r * 0.68;
            let in_start = 1.92f32;
            let in_end = 3.92f32;
            for i in 0..=12 {
                let t = i as f32 / 12.0;
                let a = in_start + t * (in_end - in_start);
                pts.push(Pos2::new(
                    inner_center.x + a.cos() * inner_r,
                    inner_center.y + a.sin() * inner_r,
                ));
            }
            painter.add(egui::Shape::closed_line(pts, s));
        }
        Icon::Settings => {
            let rows = [(-0.55, -0.25), (0.0, 0.35), (0.55, -0.1)];
            for &(dy, kx) in &rows {
                let y = center.y + dy * r;
                painter.line_segment(
                    [
                        Pos2::new(center.x - r * 0.85, y),
                        Pos2::new(center.x + r * 0.85, y),
                    ],
                    s,
                );
                painter.circle_filled(Pos2::new(center.x + kx * r, y), 2.3, color);
            }
        }
        Icon::Send => {
            let tip = Pos2::new(center.x + r * 0.88, center.y);
            let top_left = Pos2::new(center.x - r * 0.78, center.y - r * 0.72);
            let mid_notch = Pos2::new(center.x - r * 0.36, center.y);
            let bot_left = Pos2::new(center.x - r * 0.78, center.y + r * 0.72);
            let outline = vec![tip, top_left, mid_notch, bot_left];
            painter.add(egui::Shape::closed_line(outline, Stroke::new(1.6, color)));
            painter.line_segment([mid_notch, tip], Stroke::new(1.4, color));
        }
        Icon::Trash => {
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.75, center.y - r * 0.45),
                    Pos2::new(center.x + r * 0.75, center.y - r * 0.45),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.28, center.y - r * 0.75),
                    Pos2::new(center.x + r * 0.28, center.y - r * 0.75),
                ],
                s,
            );
            let body = Rect::from_min_max(
                Pos2::new(center.x - r * 0.55, center.y - r * 0.45),
                Pos2::new(center.x + r * 0.55, center.y + r * 0.78),
            );
            painter.rect_stroke(body, Rounding::same(1.5), s);
        }
        Icon::Edit => {
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.65, center.y + r * 0.65),
                    Pos2::new(center.x + r * 0.55, center.y - r * 0.55),
                ],
                Stroke::new(1.8, color),
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + r * 0.3, center.y - r * 0.8),
                    Pos2::new(center.x + r * 0.8, center.y - r * 0.3),
                ],
                s,
            );
        }
        Icon::ChevronRight => {
            let pts = vec![
                Pos2::new(center.x - r * 0.25, center.y - r * 0.55),
                Pos2::new(center.x + r * 0.35, center.y),
                Pos2::new(center.x - r * 0.25, center.y + r * 0.55),
            ];
            painter.add(egui::Shape::line(pts, s));
        }
        Icon::ChevronDown => {
            let pts = vec![
                Pos2::new(center.x - r * 0.55, center.y - r * 0.25),
                Pos2::new(center.x, center.y + r * 0.35),
                Pos2::new(center.x + r * 0.55, center.y - r * 0.25),
            ];
            painter.add(egui::Shape::line(pts, s));
        }
        Icon::Check => {
            let pts = vec![
                Pos2::new(center.x - r * 0.55, center.y + r * 0.05),
                Pos2::new(center.x - r * 0.12, center.y + r * 0.48),
                Pos2::new(center.x + r * 0.6, center.y - r * 0.42),
            ];
            painter.add(egui::Shape::line(pts, Stroke::new(2.0, color)));
        }
        Icon::Lock => {
            let body = Rect::from_min_max(
                Pos2::new(center.x - r * 0.55, center.y - r * 0.05),
                Pos2::new(center.x + r * 0.55, center.y + r * 0.72),
            );
            painter.rect_stroke(body, Rounding::same(2.0), s);
            let arch = Rect::from_min_max(
                Pos2::new(center.x - r * 0.34, center.y - r * 0.68),
                Pos2::new(center.x + r * 0.34, center.y - r * 0.05),
            );
            painter.rect_stroke(arch, Rounding::same(3.0), s);
        }
    }
}

fn draw_drag_grip(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    color: Color32,
    hover_color: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(14.0, 22.0), Sense::click_and_drag());
    let dot_col = if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
        hover_color
    } else {
        color
    };
    let cx = rect.center().x;
    let cy = rect.center().y;
    for &dx in &[-2.4, 2.4] {
        for &dy in &[-4.5, 0.0, 4.5] {
            ui.painter()
                .circle_filled(Pos2::new(cx + dx, cy + dy), 1.35, dot_col);
        }
    }
    let _ = id_salt;
    resp.on_hover_text("Drag to reorder")
}

fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    tooltip: &str,
    active: bool,
    pal: &Palette,
) -> egui::Response {
    let size = Vec2::splat(30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if active {
        Color32::from_rgba_unmultiplied(pal.win_blue.r(), pal.win_blue.g(), pal.win_blue.b(), 44)
    } else if resp.hovered() {
        pal.surface_hover
    } else {
        Color32::TRANSPARENT
    };
    let fg = if active {
        pal.cyan
    } else if resp.hovered() {
        pal.text
    } else {
        pal.text_muted
    };
    ui.painter().rect_filled(rect, Rounding::same(7.0), bg);
    if active {
        ui.painter().rect_stroke(
            rect,
            Rounding::same(7.0),
            Stroke::new(1.0_f32, pal.win_blue),
        );
    }
    draw_icon(ui.painter(), rect.center(), 15.0, icon, fg);
    animate_button_response(ui, &resp, pal, 7.0);
    resp.on_hover_text(tooltip)
}

fn animate_button_response(ui: &Ui, response: &egui::Response, pal: &Palette, rounding: f32) {
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    let press_t = ui.ctx().animate_bool_with_time(
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        0.08,
    );
    if hover_t > 0.01 || press_t > 0.01 {
        let alpha = (hover_t * 48.0 + press_t * 30.0).clamp(0.0, 78.0) as u8;
        let tint = Color32::from_rgba_unmultiplied(pal.cyan.r(), pal.cyan.g(), pal.cyan.b(), alpha);
        ui.painter().rect_stroke(
            response.rect.expand(hover_t * 0.6),
            Rounding::same(rounding),
            Stroke::new(1.0_f32, tint),
        );
    }
}

fn animated_button(ui: &mut Ui, button: egui::Button, pal: &Palette) -> egui::Response {
    let response = ui.add(button);
    animate_button_response(ui, &response, pal, 6.0);
    response
}

fn settings_section_header(ui: &mut Ui, title: &str, pal: &Palette) {
    ui.add_space(6.0);
    Frame::none()
        .fill(pal.input_bg)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(7.0))
        .inner_margin(Margin::symmetric(8.0, 5.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (accent_rect, _) = ui.allocate_exact_size(Vec2::new(3.0, 17.0), Sense::hover());
                ui.painter()
                    .rect_filled(accent_rect, Rounding::same(1.5), pal.cyan);
                ui.label(
                    egui::RichText::new(title)
                        .strong()
                        .size(13.5)
                        .color(pal.text),
                );
            });
        });
    ui.add_space(5.0);
}

fn modal_field(ui: &mut Ui, title: &str, pal: &Palette, content: impl FnOnce(&mut Ui)) {
    Frame::none()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(9.0, 7.0))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(title)
                    .strong()
                    .size(12.0)
                    .color(pal.text),
            );
            ui.add_space(5.0);
            content(ui);
        });
    ui.add_space(7.0);
}

fn add_animated_drop_gap(ui: &mut Ui, task_id: u64, after: bool, open: bool, size: f32) {
    let gap = ui.ctx().animate_value_with_time(
        Id::new(("task_drop_gap", task_id, after)),
        if open { size } else { 0.0 },
        0.14,
    );
    if gap > 0.1 {
        ui.add_space(gap);
    }
}

// ============================================================================
// Aspect-Ratio Preserving Cover UV Math & Semantic Version Comparison
// ============================================================================

fn compute_cover_uv(img_aspect: f32, target_aspect: f32, align_x: f32, align_y: f32) -> Rect {
    if img_aspect <= 0.0 || target_aspect <= 0.0 {
        return Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
    }
    if img_aspect > target_aspect {
        let uv_w = (target_aspect / img_aspect).clamp(0.01, 1.0);
        let u_min = (align_x - uv_w * 0.5).clamp(0.0, 1.0 - uv_w);
        Rect::from_min_max(Pos2::new(u_min, 0.0), Pos2::new(u_min + uv_w, 1.0))
    } else {
        let uv_h = (img_aspect / target_aspect).clamp(0.01, 1.0);
        let v_min = (align_y - uv_h * 0.5).clamp(0.0, 1.0 - uv_h);
        Rect::from_min_max(Pos2::new(0.0, v_min), Pos2::new(1.0, v_min + uv_h))
    }
}

fn is_newer_version(remote: &str, local: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.trim_start_matches('v')
            .split('.')
            .filter_map(|p| p.parse::<u32>().ok())
            .collect()
    };
    let r = parse(remote);
    let l = parse(local);
    for i in 0..r.len().max(l.len()) {
        let rv = *r.get(i).unwrap_or(&0);
        let lv = *l.get(i).unwrap_or(&0);
        if rv > lv {
            return true;
        }
        if rv < lv {
            return false;
        }
    }
    false
}

// ============================================================================
// Seamless Auto-Updater
// ============================================================================

#[derive(Clone)]
struct UpdateInfo {
    version: String,
    download_url: String,
}

enum UpdateMsg {
    UpToDate,
    Available(UpdateInfo),
    Error(String),
    ReadyToInstall(PathBuf),
}

/// Resolve the download URL for a release payload.
///
/// Prefers an explicit top-level `download_url` (e.g. a hosted `latest.json`),
/// otherwise returns the first release asset whose URL ends in `.exe`, which is
/// the shape the GitHub Releases API exposes.
fn select_exe_asset(val: &Value) -> Option<String> {
    if let Some(url) = val.get("download_url").and_then(|v| v.as_str()) {
        return Some(url.to_string());
    }
    val.get("assets")
        .and_then(|v| v.as_array())
        .and_then(|assets| {
            assets.iter().find_map(|asset| {
                asset
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .filter(|url| url.ends_with(".exe"))
                    .map(|url| url.to_string())
            })
        })
}

fn spawn_check_update(url: String) -> Receiver<UpdateMsg> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let resp = ureq::get(&url)
            .set("User-Agent", "TODO-Updater")
            .set("Accept", "application/json")
            .call();

        match resp {
            Ok(r) => match r.into_json::<Value>() {
                Ok(val) => {
                    let version_opt = val
                        .get("version")
                        .and_then(|v| v.as_str())
                        .or_else(|| val.get("tag_name").and_then(|v| v.as_str()));

                    let dl_url = select_exe_asset(&val);

                    match (version_opt, dl_url) {
                        (Some(ver), Some(u)) => {
                            if is_newer_version(ver, APP_VERSION) {
                                let _ = tx.send(UpdateMsg::Available(UpdateInfo {
                                    version: ver.trim_start_matches('v').to_string(),
                                    download_url: u,
                                }));
                            } else {
                                let _ = tx.send(UpdateMsg::UpToDate);
                            }
                        }
                        _ => {
                            let _ = tx.send(UpdateMsg::Error(
                                "Manifest missing version or .exe download_url.".into(),
                            ));
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(UpdateMsg::Error(format!("Invalid JSON response: {}", e)));
                }
            },
            Err(e) => {
                let _ = tx.send(UpdateMsg::Error(format!("Update check failed: {}", e)));
            }
        }
    });
    rx
}

fn spawn_download_and_stage(url: String) -> Receiver<UpdateMsg> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let resp = ureq::get(&url).set("User-Agent", "TODO-Updater").call();
        match resp {
            Ok(r) => {
                let mut reader = r.into_reader();
                let mut bytes = Vec::new();
                if let Err(e) = std::io::Read::read_to_end(&mut reader, &mut bytes) {
                    let _ = tx.send(UpdateMsg::Error(format!("Download interrupted: {}", e)));
                    return;
                }
                if bytes.len() < 100_000 {
                    let _ = tx.send(UpdateMsg::Error(
                        "Downloaded binary was unexpectedly small; aborted.".into(),
                    ));
                    return;
                }
                let staged = std::env::temp_dir().join("TODO_update.exe");
                if let Err(e) = std::fs::write(&staged, &bytes) {
                    let _ = tx.send(UpdateMsg::Error(format!("Could not stage update: {}", e)));
                    return;
                }
                let _ = tx.send(UpdateMsg::ReadyToInstall(staged));
            }
            Err(e) => {
                let _ = tx.send(UpdateMsg::Error(format!("Download failed: {}", e)));
            }
        }
    });
    rx
}

fn apply_staged_update_and_relaunch(staged_exe: &std::path::Path) -> std::io::Result<()> {
    let current_exe = std::env::current_exe()?;
    let pid = std::process::id();
    let script_path = std::env::temp_dir().join("todo_update_swap.ps1");

    let script = format!(
        r#"
$ErrorActionPreference = 'SilentlyContinue'
while (Get-Process -Id {pid}) {{ Start-Sleep -Milliseconds 150 }}
Start-Sleep -Milliseconds 250
Copy-Item -Path "{staged}" -Destination "{target}" -Force
Remove-Item -Path "{staged}" -Force
Start-Process -FilePath "{target}"
"#,
        pid = pid,
        staged = staged_exe.display(),
        target = current_exe.display()
    );
    std::fs::write(&script_path, script)?;

    std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            &script_path.to_string_lossy(),
        ])
        .spawn()?;

    std::process::exit(0);
}

// ============================================================================
// Built-In Model Context Protocol (MCP) JSON-RPC 2.0 Server (--mcp)
// ============================================================================

fn run_mcp_server() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    for line in stdin.lock().lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(response) = mcp_response(&req) else {
            continue;
        };
        if let Ok(out) = serde_json::to_string(&response) {
            let _ = writeln!(stdout, "{}", out);
            let _ = stdout.flush();
        }
    }
}

fn mcp_response(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

    let req_id = id?;

    let result = match method {
        "initialize" => json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": {
                "name": "todo-mcp",
                "version": APP_VERSION
            }
        }),
        "tools/list" => json!({
            "tools": [
                {
                    "name": "list_tasks",
                    "description": "List all checklist tasks with id, title, description, tag, and completed status.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "tag": { "type": "string", "description": "Optional tag filter" }
                        }
                    }
                },
                {
                    "name": "add_task",
                    "description": "Add a new task to TODO.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "title": { "type": "string" },
                            "description": { "type": "string" },
                            "tag": { "type": "string" }
                        },
                        "required": ["title"]
                    }
                },
                {
                    "name": "update_task",
                    "description": "Update an existing task's title, description, or tag.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "integer" },
                            "title": { "type": "string" },
                            "description": { "type": "string" },
                            "tag": { "type": "string" }
                        },
                        "required": ["id"]
                    }
                },
                {
                    "name": "toggle_task",
                    "description": "Toggle a task's completed status by id.",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "id": { "type": "integer" } },
                        "required": ["id"]
                    }
                },
                {
                    "name": "delete_task",
                    "description": "Delete a task by id.",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "id": { "type": "integer" } },
                        "required": ["id"]
                    }
                },
                {
                    "name": "export_tasks_json",
                    "description": "Export tasks in clean JSON format with title, description, and tag.",
                    "inputSchema": { "type": "object", "properties": {} }
                }
            ]
        }),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(json!({}));
            let tool_name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let mut data = load_data();

            let text_out = match tool_name {
                "list_tasks" => {
                    let tag_filter = args.get("tag").and_then(|t| t.as_str());
                    let filtered: Vec<&Task> = data
                        .tasks
                        .iter()
                        .filter(|t| tag_filter.map_or(true, |tf| t.tag == tf))
                        .collect();
                    serde_json::to_string_pretty(&filtered).unwrap_or_default()
                }
                "add_task" => {
                    let title = args
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if title.is_empty() {
                        "Error: title cannot be empty".into()
                    } else {
                        let desc = args
                            .get("description")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let tag = args
                            .get("tag")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| {
                                data.tags
                                    .first()
                                    .cloned()
                                    .unwrap_or_else(|| "Personal".into())
                            });
                        if !tag.is_empty() && !data.tags.contains(&tag) {
                            data.tags.push(tag.clone());
                        }
                        let t = Task {
                            id: data.next_id,
                            title,
                            description: desc,
                            tag,
                            completed: false,
                        };
                        data.next_id += 1;
                        data.tasks.insert(0, t.clone());
                        save_data(&data);
                        serde_json::to_string_pretty(&t).unwrap_or_default()
                    }
                }
                "update_task" => {
                    let id = args.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                    if let Some(t) = data.tasks.iter_mut().find(|t| t.id == id) {
                        if let Some(title) = args.get("title").and_then(|v| v.as_str()) {
                            if !title.trim().is_empty() {
                                t.title = title.trim().to_string();
                            }
                        }
                        if let Some(desc) = args.get("description").and_then(|v| v.as_str()) {
                            t.description = desc.trim().to_string();
                        }
                        if let Some(tag) = args.get("tag").and_then(|v| v.as_str()) {
                            t.tag = tag.trim().to_string();
                        }
                        let res = serde_json::to_string_pretty(&t).unwrap_or_default();
                        save_data(&data);
                        res
                    } else {
                        format!("Error: task id {} not found", id)
                    }
                }
                "toggle_task" => {
                    let id = args.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                    if let Some(t) = data.tasks.iter_mut().find(|t| t.id == id) {
                        t.completed = !t.completed;
                        let res = serde_json::to_string_pretty(&t).unwrap_or_default();
                        save_data(&data);
                        res
                    } else {
                        format!("Error: task id {} not found", id)
                    }
                }
                "delete_task" => {
                    let id = args.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                    let before = data.tasks.len();
                    data.tasks.retain(|t| t.id != id);
                    if data.tasks.len() < before {
                        save_data(&data);
                        format!("Deleted task {}", id)
                    } else {
                        format!("Error: task id {} not found", id)
                    }
                }
                "export_tasks_json" => build_export_json(&data.tasks).unwrap_or_default(),
                _ => format!("Unknown tool: {}", tool_name),
            };

            json!({
                "content": [{ "type": "text", "text": text_out }]
            })
        }
        _ => json!({}),
    };

    Some(json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "result": result
    }))
}

// ============================================================================
// Main GUI Application State
// ============================================================================

enum TaskAction {
    Toggle(u64),
    Delete(u64),
    Edit(u64),
}

struct ChecklistApp {
    data: AppData,
    selected_tag_filter: String,
    last_disk_sync: Instant,
    last_known_mtime: Option<SystemTime>,
    show_add_modal: bool,
    new_title: String,
    new_desc: String,
    new_tag: String,

    editing_id: Option<u64>,
    edit_modal_closing: bool,
    edit_title: String,
    edit_desc: String,
    edit_tag: String,

    dragging_task_id: Option<u64>,
    drag_over_task_id: Option<u64>,
    drag_insert_after: bool,
    drop_animation_slot: Option<(u64, bool)>,
    drag_grab_offset: Option<Vec2>,
    drag_card_size: Vec2,

    show_settings: bool,
    new_custom_tag: String,
    export_status: Option<String>,
    update_rx: Option<Receiver<UpdateMsg>>,
    update_status: String,
    available_update: Option<UpdateInfo>,
    updating_in_progress: bool,

    bg_texture: Option<TextureHandle>,
    bg_img_size: Option<[usize; 2]>,
    bg_error: Option<String>,
}

impl ChecklistApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let data = load_data();
        let default_tag = data
            .tags
            .first()
            .cloned()
            .unwrap_or_else(|| "Personal".into());
        let mtime = std::fs::metadata(data_file_path())
            .ok()
            .and_then(|m| m.modified().ok());

        let mut app = Self {
            data,
            selected_tag_filter: "All".into(),
            last_disk_sync: Instant::now(),
            last_known_mtime: mtime,
            show_add_modal: false,
            new_title: String::new(),
            new_desc: String::new(),
            new_tag: default_tag,
            editing_id: None,
            edit_modal_closing: false,
            edit_title: String::new(),
            edit_desc: String::new(),
            edit_tag: String::new(),
            dragging_task_id: None,
            drag_over_task_id: None,
            drag_insert_after: false,
            drop_animation_slot: None,
            drag_grab_offset: None,
            drag_card_size: Vec2::ZERO,
            show_settings: false,
            new_custom_tag: String::new(),
            export_status: None,
            update_rx: None,
            update_status: format!("Current version: v{}", APP_VERSION),
            available_update: None,
            updating_in_progress: false,
            bg_texture: None,
            bg_img_size: None,
            bg_error: None,
        };
        if let Some(path) = app.data.bg_path.clone() {
            app.load_background(&cc.egui_ctx, &path);
        }
        app
    }

    fn begin_task_drag(&mut self, task_id: u64) {
        self.dragging_task_id = Some(task_id);
        self.drag_grab_offset = None;
    }

    fn draw_drag_preview(&self, ctx: &egui::Context, pal: &Palette) {
        let Some(task_id) = self.dragging_task_id else {
            return;
        };
        let Some(task) = self.data.tasks.iter().find(|task| task.id == task_id) else {
            return;
        };
        let Some(pointer) = ctx.pointer_interact_pos() else {
            return;
        };
        let Some(grab_offset) = self.drag_grab_offset else {
            return;
        };

        let rect = Rect::from_min_size(pointer - grab_offset, self.drag_card_size);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            Id::new("task_drag_preview"),
        ));
        painter.rect_filled(
            rect.translate(Vec2::new(0.0, 4.0)),
            Rounding::same(10.0),
            Color32::from_black_alpha(92),
        );
        painter.rect_filled(rect, Rounding::same(10.0), pal.surface_solid);
        painter.rect_stroke(rect, Rounding::same(10.0), Stroke::new(1.5_f32, pal.cyan));

        let content = painter.with_clip_rect(rect.shrink(10.0));
        content.text(
            rect.left_top() + Vec2::new(10.0, 9.0),
            egui::Align2::LEFT_TOP,
            &task.title,
            FontId::proportional(14.5),
            if task.completed {
                pal.text_muted
            } else {
                pal.text
            },
        );
        if self.data.density == DensityMode::Detailed && !task.description.is_empty() {
            content.text(
                rect.left_top() + Vec2::new(10.0, 30.0),
                egui::Align2::LEFT_TOP,
                &task.description,
                FontId::proportional(12.0),
                pal.text_muted,
            );
        }
        if !task.tag.is_empty() {
            content.text(
                Pos2::new(rect.left() + 10.0, rect.bottom() - 9.0),
                egui::Align2::LEFT_BOTTOM,
                &task.tag,
                FontId::proportional(11.0),
                pal.cyan,
            );
        }
    }

    fn persist(&mut self) {
        save_data(&self.data);
        self.last_known_mtime = std::fs::metadata(data_file_path())
            .ok()
            .and_then(|m| m.modified().ok());
    }

    fn sync_from_disk_if_external_change(&mut self) {
        if self.last_disk_sync.elapsed() < Duration::from_millis(900) {
            return;
        }
        self.last_disk_sync = Instant::now();
        if let Ok(meta) = std::fs::metadata(data_file_path()) {
            if let Ok(mtime) = meta.modified() {
                if self.last_known_mtime != Some(mtime) {
                    self.last_known_mtime = Some(mtime);
                    let disk_data = load_data();
                    self.data.tasks = disk_data.tasks;
                    self.data.tags = disk_data.tags;
                    self.data.next_id = disk_data.next_id;
                }
            }
        }
    }

    fn load_background(&mut self, ctx: &egui::Context, path: &str) {
        match image::open(path) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_image = egui::ColorImage::from_rgba_unmultiplied(
                    size,
                    rgba.as_flat_samples().as_slice(),
                );
                let tex = ctx.load_texture("user_bg", color_image, TextureOptions::LINEAR);
                self.bg_texture = Some(tex);
                self.bg_img_size = Some(size);
                self.bg_error = None;
            }
            Err(e) => {
                self.bg_texture = None;
                self.bg_img_size = None;
                self.bg_error = Some(format!("Could not load image: {}", e));
            }
        }
    }

    fn apply_egui_visuals(&self, ctx: &egui::Context, pal: &Palette) {
        let mut visuals = match self.data.theme {
            ThemeMode::Dark => egui::Visuals::dark(),
            ThemeMode::Light => egui::Visuals::light(),
        };
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = pal.surface_solid;
        visuals.window_stroke = Stroke::new(1.0, pal.border);
        visuals.window_rounding = Rounding::same(12.0);
        visuals.selection.bg_fill = pal.win_blue;
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text);
        visuals.widgets.inactive.bg_fill = pal.input_bg;
        visuals.widgets.inactive.weak_bg_fill = pal.input_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text);
        visuals.widgets.hovered.bg_fill = pal.surface_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.win_blue);
        visuals.widgets.active.bg_fill = pal.win_blue;
        visuals.extreme_bg_color = pal.input_bg;
        ctx.set_visuals(visuals);
    }

    fn draw_background(&self, ctx: &egui::Context, pal: &Palette) {
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(screen, Rounding::ZERO, pal.bg);

        if let (Some(tex), Some([w, h])) = (&self.bg_texture, self.bg_img_size) {
            let img_aspect = w as f32 / (h.max(1) as f32);
            let win_aspect = screen.width() / screen.height().max(1.0);
            let uv = compute_cover_uv(
                img_aspect,
                win_aspect,
                self.data.bg_align_x,
                self.data.bg_align_y,
            );
            painter.image(tex.id(), screen, uv, Color32::WHITE);

            if self.data.bg_dim > 0.01 {
                let alpha = (self.data.bg_dim.clamp(0.0, 0.85) * 255.0) as u8;
                let scrim = match self.data.theme {
                    ThemeMode::Dark => Color32::from_rgba_unmultiplied(16, 17, 20, alpha),
                    ThemeMode::Light => Color32::from_rgba_unmultiplied(245, 246, 248, alpha),
                };
                painter.rect_filled(screen, Rounding::ZERO, scrim);
            }
        }
    }

    fn send_icon_submit_button(ui: &mut Ui, tooltip: &str, pal: &Palette) -> bool {
        let btn_size = Vec2::new(46.0, 32.0);
        let (rect, resp) = ui.allocate_exact_size(btn_size, Sense::click());
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(resp.id, resp.hovered(), 0.14);
        let fill = Color32::from_rgb(
            (pal.win_blue.r() as f32 + hover_t * 14.0).min(255.0) as u8,
            (pal.win_blue.g() as f32 + hover_t * 18.0).min(255.0) as u8,
            (pal.win_blue.b() as f32 + hover_t * 22.0).min(255.0) as u8,
        );
        ui.painter().rect_filled(rect, Rounding::same(7.0), fill);
        draw_icon(
            ui.painter(),
            rect.center(),
            16.0,
            Icon::Send,
            Color32::WHITE,
        );
        animate_button_response(ui, &resp, pal, 7.0);
        resp.on_hover_text(tooltip).clicked()
    }

    fn render_add_task_modal(&mut self, ctx: &egui::Context, pal: &Palette) {
        let visibility = ctx.animate_bool_with_time(
            Id::new("new_task_modal_visibility"),
            self.show_add_modal,
            0.16,
        );
        if !self.show_add_modal && visibility <= 0.01 {
            return;
        }
        let mut open = true;
        let mut submit_clicked = false;

        egui::Window::new("New Task")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(350.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::none()
                    .fill(pal.surface_solid.gamma_multiply(visibility))
                    .stroke(Stroke::new(visibility, pal.border))
                    .rounding(Rounding::same(12.0)),
            )
            .show(ctx, |ui| {
                ui.set_opacity(visibility);
                ui.add_space((1.0 - visibility) * 8.0);
                modal_field(ui, "Title", pal, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_title)
                            .hint_text("Enter task title...")
                            .desired_width(f32::INFINITY),
                    );
                });
                modal_field(ui, "Description", pal, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.new_desc)
                            .hint_text("Enter task details (optional)...")
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    );
                });
                modal_field(ui, "Tag", pal, |ui| {
                    egui::ComboBox::from_id_salt("modal_new_tag")
                        .width(120.0)
                        .selected_text(&self.new_tag)
                        .show_ui(ui, |ui| {
                            for t in &self.data.tags {
                                ui.selectable_value(&mut self.new_tag, t.clone(), t);
                            }
                        });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if Self::send_icon_submit_button(ui, "Add task to list", pal) {
                        submit_clicked = true;
                    }
                });
            });

        if !open {
            self.show_add_modal = false;
        }
        if submit_clicked {
            let title = self.new_title.trim();
            if !title.is_empty() {
                let task = Task {
                    id: self.data.next_id,
                    title: title.to_string(),
                    description: self.new_desc.trim().to_string(),
                    tag: self.new_tag.clone(),
                    completed: false,
                };
                self.data.next_id += 1;
                self.data.tasks.insert(0, task);
                self.new_title.clear();
                self.new_desc.clear();
                self.show_add_modal = false;
                self.persist();
            }
        }
    }

    fn render_edit_modal(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(edit_id) = self.editing_id else {
            return;
        };
        let target_open = !self.edit_modal_closing;
        let visibility =
            ctx.animate_bool_with_time(Id::new("edit_task_modal_visibility"), target_open, 0.16);
        if !target_open && visibility <= 0.01 {
            self.editing_id = None;
            self.edit_modal_closing = false;
            return;
        }
        let mut open = true;
        let mut save_clicked = false;

        egui::Window::new("Edit Task")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(350.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::none()
                    .fill(pal.surface_solid.gamma_multiply(visibility))
                    .stroke(Stroke::new(visibility, pal.border))
                    .rounding(Rounding::same(12.0)),
            )
            .show(ctx, |ui| {
                ui.set_opacity(visibility);
                ui.add_space((1.0 - visibility) * 8.0);
                modal_field(ui, "Title", pal, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.edit_title)
                            .desired_width(f32::INFINITY),
                    );
                });
                modal_field(ui, "Description", pal, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.edit_desc)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    );
                });
                modal_field(ui, "Tag", pal, |ui| {
                    egui::ComboBox::from_id_salt("modal_edit_tag")
                        .width(120.0)
                        .selected_text(&self.edit_tag)
                        .show_ui(ui, |ui| {
                            for t in &self.data.tags {
                                ui.selectable_value(&mut self.edit_tag, t.clone(), t);
                            }
                        });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if Self::send_icon_submit_button(ui, "Save changes", pal) {
                        save_clicked = true;
                    }
                });
            });

        if !open {
            self.edit_modal_closing = true;
        }
        if save_clicked {
            if let Some(task) = self.data.tasks.iter_mut().find(|t| t.id == edit_id) {
                if !self.edit_title.trim().is_empty() {
                    task.title = self.edit_title.trim().to_string();
                }
                task.description = self.edit_desc.trim().to_string();
                task.tag = self.edit_tag.clone();
            }
            self.edit_modal_closing = true;
            self.persist();
        }
        if self.edit_modal_closing && visibility <= 0.01 {
            self.editing_id = None;
            self.edit_modal_closing = false;
        }
    }

    fn render_task_card(
        &mut self,
        ui: &mut Ui,
        task: &Task,
        pal: &Palette,
        allow_status_toggle: bool,
        allow_drag_reorder: bool,
        tile_size: Option<Vec2>,
        actions: &mut Vec<TaskAction>,
    ) {
        let is_grid = tile_size.is_some();
        let is_detailed = self.data.density == DensityMode::Detailed;
        let is_being_dragged = self.dragging_task_id == Some(task.id);

        let stroke_col = if is_being_dragged {
            pal.cyan
        } else {
            pal.border
        };

        let card_resp = Frame::none()
            .fill(pal.surface)
            .stroke(Stroke::new(
                if is_being_dragged { 1.5 } else { 1.0 },
                stroke_col,
            ))
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::symmetric(8.0, 10.0))
            .show(ui, |ui| {
                if let Some(sz) = tile_size {
                    ui.set_min_size(sz);
                    ui.set_max_size(sz);
                } else {
                    ui.set_width(ui.available_width());
                }

                if is_grid {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            if allow_drag_reorder {
                                let g_left = draw_drag_grip(
                                    ui,
                                    ("grip_l", task.id),
                                    pal.text_muted,
                                    pal.cyan,
                                );
                                if g_left.drag_started() {
                                    self.begin_task_drag(task.id);
                                }
                            }
                            self.render_checkbox(ui, task, pal, allow_status_toggle, actions);

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if allow_drag_reorder {
                                    let g_right = draw_drag_grip(
                                        ui,
                                        ("grip_r", task.id),
                                        pal.text_muted,
                                        pal.cyan,
                                    );
                                    if g_right.drag_started() {
                                        self.begin_task_drag(task.id);
                                    }
                                }
                                if icon_button(ui, Icon::Trash, "Delete task", false, pal).clicked()
                                {
                                    actions.push(TaskAction::Delete(task.id));
                                }
                                if icon_button(ui, Icon::Edit, "Edit task", false, pal).clicked() {
                                    actions.push(TaskAction::Edit(task.id));
                                }
                            });
                        });

                        ui.add_space(6.0);
                        let mut title_rt = egui::RichText::new(&task.title)
                            .size(14.5)
                            .strong()
                            .color(if task.completed {
                                pal.text_muted
                            } else {
                                pal.text
                            });
                        if task.completed {
                            title_rt = title_rt.strikethrough();
                        }
                        ui.add(egui::Label::new(title_rt).wrap());

                        if is_detailed && !task.description.is_empty() {
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&task.description)
                                        .size(12.5)
                                        .color(pal.text_muted),
                                )
                                .wrap(),
                            );
                        }

                        if !task.tag.is_empty() {
                            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                                self.render_tag_pill(ui, &task.tag, pal);
                            });
                        }
                    });
                } else {
                    ui.horizontal_top(|ui| {
                        if allow_drag_reorder {
                            let g_left =
                                draw_drag_grip(ui, ("grip_l", task.id), pal.text_muted, pal.cyan);
                            if g_left.drag_started() {
                                self.begin_task_drag(task.id);
                            }
                        }

                        self.render_checkbox(ui, task, pal, allow_status_toggle, actions);
                        ui.add_space(4.0);

                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 88.0).max(70.0));
                            ui.horizontal_wrapped(|ui| {
                                let mut title_rt = egui::RichText::new(&task.title)
                                    .size(14.5)
                                    .color(if task.completed {
                                        pal.text_muted
                                    } else {
                                        pal.text
                                    });
                                if task.completed {
                                    title_rt = title_rt.strikethrough();
                                }
                                ui.label(title_rt);
                                if !task.tag.is_empty() {
                                    self.render_tag_pill(ui, &task.tag, pal);
                                }
                            });

                            if is_detailed && !task.description.is_empty() {
                                ui.add_space(3.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&task.description)
                                            .size(12.5)
                                            .color(pal.text_muted),
                                    )
                                    .wrap(),
                                );
                            }
                        });

                        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                            if allow_drag_reorder {
                                let g_right = draw_drag_grip(
                                    ui,
                                    ("grip_r", task.id),
                                    pal.text_muted,
                                    pal.cyan,
                                );
                                if g_right.drag_started() {
                                    self.begin_task_drag(task.id);
                                }
                            }
                            if icon_button(ui, Icon::Trash, "Delete task", false, pal).clicked() {
                                actions.push(TaskAction::Delete(task.id));
                            }
                            if icon_button(ui, Icon::Edit, "Edit task", false, pal).clicked() {
                                actions.push(TaskAction::Edit(task.id));
                            }
                        });
                    });
                }
            })
            .response;

        if self.dragging_task_id == Some(task.id) && self.drag_grab_offset.is_none() {
            if let Some(pointer) = ui.ctx().pointer_interact_pos() {
                self.drag_grab_offset = Some(pointer - card_resp.rect.min);
                self.drag_card_size = card_resp.rect.size();
            }
        }

        if is_being_dragged {
            ui.painter().rect_filled(
                card_resp.rect,
                Rounding::same(10.0),
                pal.bg.gamma_multiply(0.72),
            );
            ui.painter().rect_stroke(
                card_resp.rect,
                Rounding::same(10.0),
                Stroke::new(1.0_f32, pal.cyan.gamma_multiply(0.55)),
            );
        } else {
            let hover_t = ui.ctx().animate_bool_with_time(
                Id::new(("task_card_hover", task.id)),
                card_resp.hovered(),
                0.12,
            );
            if hover_t > 0.01 {
                ui.painter().rect_stroke(
                    card_resp.rect,
                    Rounding::same(10.0),
                    Stroke::new(1.0_f32, pal.cyan.gamma_multiply(hover_t * 0.35)),
                );
            }
        }

        if allow_drag_reorder {
            if let Some(drag_id) = self.dragging_task_id {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if drag_id != task.id {
                    if let Some(ptr) = ui.ctx().pointer_interact_pos() {
                        if card_resp.rect.expand(4.0).contains(ptr) {
                            let after = if is_grid {
                                ptr.x > card_resp.rect.center().x
                            } else {
                                ptr.y > card_resp.rect.center().y
                            };
                            self.drag_over_task_id = Some(task.id);
                            self.drag_insert_after = after;
                        }
                    }
                }
            }
        }
    }

    fn render_checkbox(
        &self,
        ui: &mut Ui,
        task: &Task,
        pal: &Palette,
        allow_toggle: bool,
        actions: &mut Vec<TaskAction>,
    ) {
        let sense = if allow_toggle {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), sense);
        let center = rect.center();
        let radius = 9.0;

        let anim_t =
            ui.ctx()
                .animate_bool_with_time(Id::new(("chk_anim", task.id)), task.completed, 0.16);

        if anim_t > 0.01 {
            let base = if allow_toggle {
                pal.win_blue
            } else {
                pal.text_muted
            };
            let alpha = ((if allow_toggle { 255.0 } else { 145.0 }) * anim_t) as u8;
            let fill = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha);
            ui.painter()
                .circle_filled(center, radius * (0.7 + 0.3 * anim_t), fill);
            if anim_t > 0.45 {
                draw_icon(
                    ui.painter(),
                    center,
                    11.0 * anim_t,
                    Icon::Check,
                    Color32::WHITE,
                );
            }
        }
        if anim_t < 0.99 {
            let stroke_col = if resp.hovered() && allow_toggle {
                pal.cyan
            } else {
                pal.text_muted
            };
            ui.painter()
                .circle_stroke(center, radius, Stroke::new(1.6, stroke_col));
        }

        if allow_toggle {
            let tip = if task.completed {
                "Mark as undone"
            } else {
                "Mark as completed"
            };
            if resp.on_hover_text(tip).clicked() {
                actions.push(TaskAction::Toggle(task.id));
            }
        } else {
            resp.on_hover_text(
                "Read-only in Completed section. Enable 'Show completed in main list' in Settings to revert.",
            );
        }
    }

    fn render_tag_pill(&self, ui: &mut Ui, tag: &str, pal: &Palette) {
        Frame::none()
            .fill(pal.tag_bg)
            .stroke(Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(
                    pal.win_blue.r(),
                    pal.win_blue.g(),
                    pal.win_blue.b(),
                    70,
                ),
            ))
            .rounding(Rounding::same(5.0))
            .inner_margin(Margin::symmetric(6.0, 2.0))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(tag).size(11.0).color(pal.tag_text));
            });
    }

    fn render_task_collection(
        &mut self,
        ui: &mut Ui,
        tasks: &[Task],
        pal: &Palette,
        allow_status_toggle: bool,
        allow_drag_reorder: bool,
        actions: &mut Vec<TaskAction>,
    ) {
        match self.data.layout {
            LayoutMode::List => {
                for task in tasks {
                    let before = self.drop_animation_slot == Some((task.id, false));
                    add_animated_drop_gap(ui, task.id, false, before, 14.0);
                    self.render_task_card(
                        ui,
                        task,
                        pal,
                        allow_status_toggle,
                        allow_drag_reorder,
                        None,
                        actions,
                    );
                    let after = self.drop_animation_slot == Some((task.id, true));
                    add_animated_drop_gap(ui, task.id, true, after, 14.0);
                    ui.add_space(6.0);
                }
            }
            LayoutMode::Grid => {
                let avail_w = ui.available_width().max(260.0);
                let gap = 10.0;
                let cols = ((avail_w + gap) / 195.0).floor().max(2.0) as usize;
                let tile_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32) - 16.0;
                let tile_h = if self.data.density == DensityMode::Detailed {
                    138.0
                } else {
                    80.0
                };
                let tile_sz = Vec2::new(tile_w.max(105.0), tile_h);

                for row in tasks.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for task in row {
                            let before = self.drop_animation_slot == Some((task.id, false));
                            add_animated_drop_gap(ui, task.id, false, before, 18.0);
                            self.render_task_card(
                                ui,
                                task,
                                pal,
                                allow_status_toggle,
                                allow_drag_reorder,
                                Some(tile_sz),
                                actions,
                            );
                            let after = self.drop_animation_slot == Some((task.id, true));
                            add_animated_drop_gap(ui, task.id, true, after, 18.0);
                        }
                    });
                    ui.add_space(gap);
                }
            }
        }
    }

    fn render_settings_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        let visibility = ctx.animate_bool_with_time(
            Id::new("settings_window_visibility"),
            self.show_settings,
            0.16,
        );
        if !self.show_settings && visibility <= 0.01 {
            return;
        }
        let mut open = true;
        let mut changed = false;

        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(385.0)
            .max_height(ctx.screen_rect().height() - 56.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::none()
                    .fill(pal.surface_solid.gamma_multiply(visibility))
                    .stroke(Stroke::new(visibility, pal.border))
                    .rounding(Rounding::same(12.0)),
            )
            .show(ctx, |ui| {
                ui.set_opacity(visibility);
                ui.add_space((1.0 - visibility) * 8.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    settings_section_header(ui, "Appearance & Layout", pal);

                    ui.horizontal(|ui| {
                        ui.label("Theme:");
                        let dark = ui.selectable_label(
                            self.data.theme == ThemeMode::Dark,
                            "Dark (Charcoal)",
                        );
                        animate_button_response(ui, &dark, pal, 5.0);
                        if dark.clicked() {
                            self.data.theme = ThemeMode::Dark;
                            changed = true;
                        }
                        let light = ui.selectable_label(
                            self.data.theme == ThemeMode::Light,
                            "Light (Off-White)",
                        );
                        animate_button_response(ui, &light, pal, 5.0);
                        if light.clicked() {
                            self.data.theme = ThemeMode::Light;
                            changed = true;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Layout:");
                        let list = ui.selectable_label(
                            self.data.layout == LayoutMode::List,
                            "Stacked List",
                        );
                        animate_button_response(ui, &list, pal, 5.0);
                        if list.clicked() {
                            self.data.layout = LayoutMode::List;
                            changed = true;
                        }
                        let grid = ui.selectable_label(
                            self.data.layout == LayoutMode::Grid,
                            "Large Tiles",
                        );
                        animate_button_response(ui, &grid, pal, 5.0);
                        if grid.clicked() {
                            self.data.layout = LayoutMode::Grid;
                            changed = true;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Density:");
                        let compact =
                            ui.selectable_label(self.data.density == DensityMode::Compact, "Compact");
                        animate_button_response(ui, &compact, pal, 5.0);
                        if compact.clicked() {
                            self.data.density = DensityMode::Compact;
                            changed = true;
                        }
                        let detailed = ui.selectable_label(
                            self.data.density == DensityMode::Detailed,
                            "Detailed",
                        );
                        animate_button_response(ui, &detailed, pal, 5.0);
                        if detailed.clicked() {
                            self.data.density = DensityMode::Detailed;
                            changed = true;
                        }
                    });

                    settings_section_header(ui, "Completed Tasks", pal);
                    let completed_checkbox = ui.checkbox(
                        &mut self.data.show_completed_in_main,
                        "Show completed tasks in main list",
                    );
                    animate_button_response(ui, &completed_checkbox, pal, 4.0);
                    if completed_checkbox.changed() {
                        changed = true;
                    }
                    ui.label(
                        egui::RichText::new(
                            "When enabled, completed tasks appear ticked in the main list and can be reverted there. In the Completed section, status is read-only.",
                        )
                        .size(11.5)
                        .color(pal.text_muted),
                    );

                    settings_section_header(ui, "Tags / Categories", pal);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_custom_tag)
                                .hint_text("New tag name...")
                                .desired_width(180.0),
                        );
                        if animated_button(ui, egui::Button::new("Add Tag"), pal).clicked() {
                            let t = self.new_custom_tag.trim().to_string();
                            if !t.is_empty() && !self.data.tags.contains(&t) {
                                self.data.tags.push(t);
                                self.new_custom_tag.clear();
                                changed = true;
                            }
                        }
                    });

                    ui.add_space(4.0);
                    let mut tag_to_remove: Option<String> = None;
                    ui.horizontal_wrapped(|ui| {
                        for tag in &self.data.tags {
                            Frame::none()
                                .fill(pal.tag_bg)
                                .rounding(Rounding::same(5.0))
                                .inner_margin(Margin::symmetric(6.0, 2.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.label(
                                            egui::RichText::new(tag)
                                                .size(11.5)
                                                .color(pal.tag_text),
                                        );
                                        if self.data.tags.len() > 1
                                            && animated_button(
                                                ui,
                                                egui::Button::new(
                                                    egui::RichText::new("x")
                                                        .size(10.0)
                                                        .color(pal.text_muted),
                                                )
                                                .frame(false),
                                                pal,
                                            )
                                            .clicked()
                                        {
                                            tag_to_remove = Some(tag.clone());
                                        }
                                    });
                                });
                        }
                    });
                    if let Some(rm) = tag_to_remove {
                        self.data.tags.retain(|t| t != &rm);
                        if self.selected_tag_filter == rm {
                            self.selected_tag_filter = "All".into();
                        }
                        if self.new_tag == rm {
                            self.new_tag = self.data.tags.first().cloned().unwrap_or_default();
                        }
                        changed = true;
                    }

                    settings_section_header(ui, "Export & MCP Server", pal);
                    ui.horizontal(|ui| {
                        if animated_button(ui, egui::Button::new("Export Tasks (JSON)..."), pal)
                            .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name("TODO_tasks.json")
                                .add_filter("JSON", &["json"])
                                .save_file()
                            {
                                match build_export_json(&self.data.tasks) {
                                    Ok(json_str) => match std::fs::write(&path, json_str) {
                                        Ok(_) => {
                                            self.export_status = Some(format!(
                                                "Exported {} tasks.",
                                                self.data.tasks.len()
                                            ));
                                        }
                                        Err(e) => {
                                            self.export_status =
                                                Some(format!("Export failed: {}", e));
                                        }
                                    },
                                    Err(e) => {
                                        self.export_status =
                                            Some(format!("Serialization error: {}", e));
                                    }
                                }
                            }
                        }
                    });
                    if let Some(status) = &self.export_status {
                        ui.label(egui::RichText::new(status).size(11.5).color(pal.cyan));
                    }
                    ui.label(
                        egui::RichText::new(
                            "MCP stdio endpoint: run TODO.exe --mcp in any MCP client.",
                        )
                        .size(11.5)
                        .color(pal.text_muted),
                    );

                    settings_section_header(ui, "App Updates", pal);
                    ui.label(
                        egui::RichText::new("Manifest / GitHub Release Endpoint:")
                            .size(11.5)
                            .color(pal.text_muted),
                    );
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.data.update_manifest_url)
                                .desired_width(f32::INFINITY),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let busy = self.update_rx.is_some() || self.updating_in_progress;
                        let check = ui.add_enabled(
                            !busy,
                            egui::Button::new("Check for Updates")
                                .fill(pal.input_bg)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(6.0)),
                        );
                        animate_button_response(ui, &check, pal, 6.0);
                        if check.clicked() {
                            self.update_status = "Checking for updates...".into();
                            self.available_update = None;
                            self.update_rx =
                                Some(spawn_check_update(self.data.update_manifest_url.clone()));
                        }

                        if let Some(info) = &self.available_update.clone() {
                            let upd_btn = egui::Button::new(
                                egui::RichText::new(format!("Update to v{}", info.version))
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(pal.win_blue);
                            let update = ui.add_enabled(!busy, upd_btn);
                            animate_button_response(ui, &update, pal, 6.0);
                            if update.clicked() {
                                self.updating_in_progress = true;
                                self.update_status =
                                    format!("Downloading v{} (data preserved)...", info.version);
                                self.update_rx =
                                    Some(spawn_download_and_stage(info.download_url.clone()));
                            }
                        }
                    });
                    ui.label(
                        egui::RichText::new(&self.update_status)
                            .size(11.5)
                            .color(pal.text_muted),
                    );

                    settings_section_header(ui, "Background & Aspect-Ratio Alignment", pal);

                    ui.horizontal(|ui| {
                        if animated_button(ui, egui::Button::new("Choose Image..."), pal).clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                                .pick_file()
                            {
                                let path_str = path.to_string_lossy().to_string();
                                self.load_background(ctx, &path_str);
                                if self.bg_error.is_none() {
                                    self.data.bg_path = Some(path_str);
                                    self.data.bg_align_x = 0.5;
                                    self.data.bg_align_y = 0.5;
                                    changed = true;
                                }
                            }
                        }
                        if self.data.bg_path.is_some()
                            && animated_button(
                                ui,
                                egui::Button::new("Clear Background"),
                                pal,
                            )
                            .clicked()
                        {
                            self.data.bg_path = None;
                            self.bg_texture = None;
                            self.bg_img_size = None;
                            self.bg_error = None;
                            changed = true;
                        }
                    });

                    if let Some(err) = &self.bg_error {
                        ui.label(egui::RichText::new(err).color(Color32::from_rgb(220, 80, 80)));
                    }

                    if let (Some(tex), Some([w, h])) = (&self.bg_texture, self.bg_img_size) {
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Image: {}x{}  |  Click or drag preview to set focal subject",
                                w, h
                            ))
                            .size(11.5)
                            .color(pal.text_muted),
                        );
                        ui.add_space(4.0);

                        let img_aspect = w as f32 / (h.max(1) as f32);
                        let max_w = ui.available_width().min(335.0);
                        let max_h = 195.0;
                        let (prev_w, prev_h) = if max_w / max_h > img_aspect {
                            (max_h * img_aspect, max_h)
                        } else {
                            (max_w, max_w / img_aspect)
                        };

                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(prev_w, prev_h), Sense::click_and_drag());

                        if resp.clicked() || resp.dragged() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                self.data.bg_align_x =
                                    ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                                self.data.bg_align_y =
                                    ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
                                changed = true;
                            }
                        }

                        let p = ui.painter();
                        p.image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        p.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0, pal.border));

                        let uv_to_preview = |uv: Rect| -> Rect {
                            Rect::from_min_max(
                                Pos2::new(
                                    rect.left() + uv.min.x * rect.width(),
                                    rect.top() + uv.min.y * rect.height(),
                                ),
                                Pos2::new(
                                    rect.left() + uv.max.x * rect.width(),
                                    rect.top() + uv.max.y * rect.height(),
                                ),
                            )
                        };

                        let uv_land = compute_cover_uv(
                            img_aspect,
                            16.0 / 9.0,
                            self.data.bg_align_x,
                            self.data.bg_align_y,
                        );
                        p.rect_stroke(
                            uv_to_preview(uv_land),
                            Rounding::ZERO,
                            Stroke::new(1.5, Color32::from_rgb(230, 232, 236)),
                        );

                        let uv_port = compute_cover_uv(
                            img_aspect,
                            9.0 / 16.0,
                            self.data.bg_align_x,
                            self.data.bg_align_y,
                        );
                        p.rect_stroke(
                            uv_to_preview(uv_port),
                            Rounding::ZERO,
                            Stroke::new(2.0, pal.win_blue),
                        );

                        let screen = ctx.screen_rect();
                        let win_aspect = screen.width() / screen.height().max(1.0);
                        let uv_win = compute_cover_uv(
                            img_aspect,
                            win_aspect,
                            self.data.bg_align_x,
                            self.data.bg_align_y,
                        );
                        p.rect_stroke(
                            uv_to_preview(uv_win),
                            Rounding::ZERO,
                            Stroke::new(2.0, pal.cyan),
                        );

                        let fp = Pos2::new(
                            rect.left() + self.data.bg_align_x * rect.width(),
                            rect.top() + self.data.bg_align_y * rect.height(),
                        );
                        p.circle_stroke(fp, 6.0, Stroke::new(1.8, Color32::WHITE));
                        p.circle_filled(fp, 2.5, pal.cyan);

                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new("Cyan: Window")
                                    .size(11.0)
                                    .color(pal.cyan),
                            );
                            ui.label(
                                egui::RichText::new("Blue: Portrait (9:16)")
                                    .size(11.0)
                                    .color(pal.win_blue),
                            );
                            ui.label(
                                egui::RichText::new("White: Landscape (16:9)")
                                    .size(11.0)
                                    .color(pal.text_muted),
                            );
                        });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Dim overlay:");
                            if ui
                                .add(
                                    egui::Slider::new(&mut self.data.bg_dim, 0.0..=0.8)
                                        .show_value(false),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            if animated_button(ui, egui::Button::new("Center"), pal).clicked() {
                                self.data.bg_align_x = 0.5;
                                self.data.bg_align_y = 0.5;
                                changed = true;
                            }
                        });
                    }
                });
            });

        if !open {
            self.show_settings = false;
        }
        if changed {
            self.persist();
        }
    }

    fn poll_update_channel(&mut self) {
        let Some(rx) = &self.update_rx else {
            return;
        };
        if let Ok(msg) = rx.try_recv() {
            self.update_rx = None;
            self.updating_in_progress = false;
            match msg {
                UpdateMsg::UpToDate => {
                    self.update_status = format!("Up to date (v{}).", APP_VERSION);
                }
                UpdateMsg::Available(info) => {
                    self.update_status = format!("Update available: v{}", info.version);
                    self.available_update = Some(info);
                }
                UpdateMsg::Error(err) => {
                    self.update_status = err;
                }
                UpdateMsg::ReadyToInstall(staged_path) => {
                    if let Err(e) = apply_staged_update_and_relaunch(&staged_path) {
                        self.update_status = format!("Failed to relaunch update: {}", e);
                    }
                }
            }
        }
    }
}

impl eframe::App for ChecklistApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_from_disk_if_external_change();
        self.poll_update_channel();

        let pal = Palette::from_theme(self.data.theme, self.bg_texture.is_some());
        self.apply_egui_visuals(ctx, &pal);
        self.draw_background(ctx, &pal);

        let mut actions: Vec<TaskAction> = Vec::new();
        let mut settings_dirty = false;
        self.drop_animation_slot = self
            .drag_over_task_id
            .map(|task_id| (task_id, self.drag_insert_after));
        self.drag_over_task_id = None;

        egui::TopBottomPanel::top("top_header")
            .frame(
                Frame::none()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.border))
                    .inner_margin(Margin::symmetric(14.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    draw_brand_logo(ui.painter(), logo_rect, pal.text, pal.cyan);

                    let pending_count = self.data.tasks.iter().filter(|t| !t.completed).count();
                    ui.label(
                        egui::RichText::new("TODO")
                            .font(FontId::proportional(19.0))
                            .strong()
                            .color(pal.text),
                    );
                    ui.label(
                        egui::RichText::new(format!("({})", pending_count))
                            .size(12.5)
                            .color(pal.text_muted),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if icon_button(ui, Icon::Settings, "Settings", self.show_settings, &pal)
                            .clicked()
                        {
                            self.show_settings = !self.show_settings;
                        }
                        let (theme_icon, theme_tip) = match self.data.theme {
                            ThemeMode::Dark => (Icon::Sun, "Switch to Light mode"),
                            ThemeMode::Light => (Icon::Moon, "Switch to Dark mode"),
                        };
                        if icon_button(ui, theme_icon, theme_tip, false, &pal).clicked() {
                            self.data.theme = match self.data.theme {
                                ThemeMode::Dark => ThemeMode::Light,
                                ThemeMode::Light => ThemeMode::Dark,
                            };
                            settings_dirty = true;
                        }
                        let (dens_icon, dens_tip) = match self.data.density {
                            DensityMode::Compact => (Icon::Detailed, "Switch to Detailed mode"),
                            DensityMode::Detailed => (Icon::Compact, "Switch to Compact mode"),
                        };
                        if icon_button(
                            ui,
                            dens_icon,
                            dens_tip,
                            self.data.density == DensityMode::Detailed,
                            &pal,
                        )
                        .clicked()
                        {
                            self.data.density = match self.data.density {
                                DensityMode::Compact => DensityMode::Detailed,
                                DensityMode::Detailed => DensityMode::Compact,
                            };
                            settings_dirty = true;
                        }
                        let (lay_icon, lay_tip) = match self.data.layout {
                            LayoutMode::List => (Icon::Grid, "Switch to Large Tiles layout"),
                            LayoutMode::Grid => (Icon::List, "Switch to Stacked List layout"),
                        };
                        if icon_button(
                            ui,
                            lay_icon,
                            lay_tip,
                            self.data.layout == LayoutMode::Grid,
                            &pal,
                        )
                        .clicked()
                        {
                            self.data.layout = match self.data.layout {
                                LayoutMode::List => LayoutMode::Grid,
                                LayoutMode::Grid => LayoutMode::List,
                            };
                            settings_dirty = true;
                        }

                        ui.add_space(4.0);
                        let new_btn = ui.add(
                            egui::Button::new(
                                egui::RichText::new("+ New")
                                    .size(12.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(pal.win_blue)
                            .stroke(Stroke::new(1.0, pal.win_blue))
                            .rounding(Rounding::same(7.0)),
                        );
                        animate_button_response(ui, &new_btn, &pal, 7.0);
                        if new_btn.on_hover_text("Create a new task").clicked() {
                            self.show_add_modal = true;
                        }
                    });
                });

                ui.add_space(6.0);
                egui::ScrollArea::horizontal()
                    .id_salt("tag_filter_strip")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let mut all_tags = vec!["All".to_string()];
                            all_tags.extend(self.data.tags.iter().cloned());
                            for tag in all_tags {
                                let selected = self.selected_tag_filter == tag;
                                let btn_fill = if selected { pal.win_blue } else { pal.input_bg };
                                let txt_col = if selected {
                                    Color32::WHITE
                                } else {
                                    pal.text_muted
                                };
                                let resp = ui.add(
                                    egui::Button::new(
                                        egui::RichText::new(&tag).size(12.0).color(txt_col),
                                    )
                                    .fill(btn_fill)
                                    .stroke(Stroke::new(
                                        1.0,
                                        if selected { pal.win_blue } else { pal.border },
                                    ))
                                    .rounding(Rounding::same(6.0)),
                                );
                                animate_button_response(ui, &resp, &pal, 6.0);
                                if resp.clicked() {
                                    self.selected_tag_filter = tag;
                                }
                            }
                        });
                    });
            });

        egui::CentralPanel::default()
            .frame(Frame::none().inner_margin(Margin::symmetric(14.0, 12.0)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let main_tasks: Vec<Task> = self
                        .data
                        .tasks
                        .iter()
                        .filter(|t| {
                            self.selected_tag_filter == "All" || t.tag == self.selected_tag_filter
                        })
                        .filter(|t| self.data.show_completed_in_main || !t.completed)
                        .cloned()
                        .collect();

                    let completed_tasks: Vec<Task> = self
                        .data
                        .tasks
                        .iter()
                        .filter(|t| {
                            self.selected_tag_filter == "All" || t.tag == self.selected_tag_filter
                        })
                        .filter(|t| t.completed)
                        .cloned()
                        .collect();

                    if main_tasks.is_empty() {
                        ui.add_space(28.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(
                                    "No tasks in this view. Click '+ New' to add one.",
                                )
                                .size(13.5)
                                .color(pal.text_muted),
                            );
                        });
                    } else {
                        self.render_task_collection(
                            ui,
                            &main_tasks,
                            &pal,
                            true,
                            true,
                            &mut actions,
                        );
                    }

                    if !completed_tasks.is_empty() {
                        ui.add_space(12.0);
                        let header_resp = Frame::none()
                            .fill(pal.surface)
                            .stroke(Stroke::new(1.0, pal.border))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (ic_rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    draw_icon(
                                        ui.painter(),
                                        ic_rect.center(),
                                        12.0,
                                        if self.data.completed_section_open {
                                            Icon::ChevronDown
                                        } else {
                                            Icon::ChevronRight
                                        },
                                        pal.text_muted,
                                    );
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Completed  {}",
                                            completed_tasks.len()
                                        ))
                                        .size(13.0)
                                        .strong()
                                        .color(pal.text),
                                    );
                                    ui.add_space(4.0);
                                    let (lk_rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                    draw_icon(
                                        ui.painter(),
                                        lk_rect.center(),
                                        11.0,
                                        Icon::Lock,
                                        pal.text_muted,
                                    );
                                });
                            })
                            .response
                            .interact(Sense::click());
                        animate_button_response(ui, &header_resp, &pal, 8.0);

                        if header_resp.clicked() {
                            self.data.completed_section_open = !self.data.completed_section_open;
                            settings_dirty = true;
                        }

                        let open_t = ctx.animate_bool_with_time(
                            Id::new("completed_accordion_anim"),
                            self.data.completed_section_open,
                            0.18,
                        );

                        if open_t > 0.05 {
                            ui.add_space(8.0 * open_t);
                            self.render_task_collection(
                                ui,
                                &completed_tasks,
                                &pal,
                                false,
                                false,
                                &mut actions,
                            );
                        }
                    }
                });
            });

        let mut data_changed = settings_dirty;
        if let Some(drag_id) = self.dragging_task_id {
            if ctx.input(|i| i.pointer.any_released()) {
                if let Some(target_id) = self.drag_over_task_id {
                    if let Some(from_idx) = self.data.tasks.iter().position(|t| t.id == drag_id) {
                        let moved = self.data.tasks.remove(from_idx);
                        if let Some(mut to_idx) =
                            self.data.tasks.iter().position(|t| t.id == target_id)
                        {
                            if self.drag_insert_after {
                                to_idx += 1;
                            }
                            let bounded = to_idx.min(self.data.tasks.len());
                            self.data.tasks.insert(bounded, moved);
                            data_changed = true;
                        } else {
                            self.data
                                .tasks
                                .insert(from_idx.min(self.data.tasks.len()), moved);
                        }
                    }
                }
                self.dragging_task_id = None;
                self.drag_over_task_id = None;
                self.drag_grab_offset = None;
                self.drag_card_size = Vec2::ZERO;
            }
        }

        for action in actions {
            match action {
                TaskAction::Toggle(id) => {
                    if let Some(t) = self.data.tasks.iter_mut().find(|t| t.id == id) {
                        t.completed = !t.completed;
                        data_changed = true;
                    }
                }
                TaskAction::Delete(id) => {
                    self.data.tasks.retain(|t| t.id != id);
                    data_changed = true;
                }
                TaskAction::Edit(id) => {
                    if let Some(t) = self.data.tasks.iter().find(|t| t.id == id) {
                        self.editing_id = Some(id);
                        self.edit_modal_closing = false;
                        self.edit_title = t.title.clone();
                        self.edit_desc = t.description.clone();
                        self.edit_tag = t.tag.clone();
                    }
                }
            }
        }
        if data_changed {
            self.persist();
        }

        self.render_add_task_modal(ctx, &pal);
        self.render_edit_modal(ctx, &pal);
        self.render_settings_window(ctx, &pal);
        self.draw_drag_preview(ctx, &pal);
    }
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--mcp") {
        run_mcp_server();
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([440.0, 750.0])
            .with_min_inner_size([320.0, 440.0])
            .with_title("TODO")
            .with_icon(generate_window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "TODO",
        options,
        Box::new(|cc| Ok(Box::new(ChecklistApp::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_embedded_brand_logo_loads_with_transparency() {
        let logo = load_brand_logo();
        assert_eq!(logo.dimensions(), (128, 128));
        assert!(logo.pixels().any(|pixel| pixel.0[3] == 0));
    }

    #[test]
    fn test_cover_uv_no_stretch() {
        let uv = compute_cover_uv(16.0 / 9.0, 9.0 / 16.0, 0.5, 0.5);
        assert!(uv.width() < 0.4);
        assert!((uv.height() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn test_version_compare() {
        assert!(is_newer_version("0.3.0", "0.2.0"));
        assert!(is_newer_version("v1.0.0", "0.9.9"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.1.9", "0.2.0"));
    }

    #[test]
    fn test_select_exe_asset() {
        // An explicit top-level download_url wins (e.g. a hosted latest.json).
        let explicit = json!({
            "download_url": "https://example.com/TODO.exe",
            "assets": [{"browser_download_url": "https://example.com/other.exe"}]
        });
        assert_eq!(
            select_exe_asset(&explicit).as_deref(),
            Some("https://example.com/TODO.exe")
        );

        // Otherwise fall back to the first asset ending in .exe, skipping others.
        let assets = json!({
            "assets": [
                {"browser_download_url": "https://example.com/TODO.msi"},
                {"browser_download_url": "https://example.com/TODO.exe"},
                {"browser_download_url": "https://example.com/setup.exe"}
            ]
        });
        assert_eq!(
            select_exe_asset(&assets).as_deref(),
            Some("https://example.com/TODO.exe")
        );

        // No usable URL yields None.
        assert_eq!(select_exe_asset(&json!({"assets": []})), None);
        assert_eq!(select_exe_asset(&json!({})), None);
    }

    #[test]
    fn test_export_json_schema() {
        let tasks = vec![Task {
            id: 1,
            title: "Ship release".into(),
            description: "Build exe and msi".into(),
            tag: "Work".into(),
            completed: false,
        }];
        let json_str = build_export_json(&tasks).unwrap();
        let v: Value = serde_json::from_str(&json_str).unwrap();
        assert_eq!(v[0]["title"], "Ship release");
        assert_eq!(v[0]["description"], "Build exe and msi");
        assert_eq!(v[0]["tag"], "Work");
    }

    #[test]
    fn test_mcp_jsonrpc_handlers() {
        let init = mcp_response(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize"
        }))
        .expect("initialize should respond");
        assert_eq!(init["jsonrpc"], "2.0");
        assert_eq!(init["id"], 1);
        assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(init["result"]["serverInfo"]["name"], "todo-mcp");

        let list = mcp_response(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        }))
        .expect("tools/list should respond");
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        for expected in [
            "list_tasks",
            "add_task",
            "update_task",
            "toggle_task",
            "delete_task",
            "export_tasks_json",
        ] {
            assert!(names.contains(&expected), "missing tool: {}", expected);
        }

        assert!(mcp_response(&json!({ "jsonrpc": "2.0", "method": "initialize" })).is_none());
    }
}
