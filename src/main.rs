#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod mcp;
mod models;
mod theme;
mod updater;

use chrono::Local;
use eframe::egui::{
    self, Align, Color32, CursorIcon, FontId, Frame, Id, Layout, Margin, Pos2, Rect, Rounding,
    Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};
use egui_phosphor::regular as ph;
use models::{
    attachments_dir, build_export_json, data_file_path, load_store, save_store, truncate_chars,
    AppStore, Attachment, ColorBand, DateFormatPreset, DensityMode, LayoutMode, ProfileData,
    Subtask, Task, ThemeMode, ThemePreset, MAX_DESC_LEN, MAX_SUBTASKS, MAX_SUBTASK_DESC_LEN,
    MAX_SUBTASK_TITLE_LEN, MAX_TITLE_LEN, MAX_URL_LEN,
};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime};
use theme::{compute_cover_uv, draw_brand_logo, generate_window_icon, Palette};
use updater::{
    apply_staged_update_and_relaunch, check_and_fire_notifications, spawn_check_update,
    spawn_download_and_stage, UpdateInfo, UpdateMsg, APP_VERSION,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SmartView {
    All,
    Deadlines,
    Urgent,
}

enum TaskAction {
    Toggle(u64),
    ToggleSubtask(u64, u64),
    Delete(u64),
    Edit(u64),
}

struct TaskFormState {
    editing_id: Option<u64>,
    title: String,
    description: String,
    tag: String,
    inline_new_tag: String,
    deadline_input: String,
    completed_at_input: String,
    is_completed: bool,
    custom_band_id: Option<String>,
    urls: Vec<String>,
    new_url_input: String,
    attachments: Vec<Attachment>,
    subtasks: Vec<Subtask>,
    new_subtask_title: String,
    new_subtask_desc: String,
    form_error: Option<String>,
}

impl Default for TaskFormState {
    fn default() -> Self {
        Self {
            editing_id: None,
            title: String::new(),
            description: String::new(),
            tag: "Personal".into(),
            inline_new_tag: String::new(),
            deadline_input: String::new(),
            completed_at_input: String::new(),
            is_completed: false,
            custom_band_id: None,
            urls: Vec::new(),
            new_url_input: String::new(),
            attachments: Vec::new(),
            subtasks: Vec::new(),
            new_subtask_title: String::new(),
            new_subtask_desc: String::new(),
            form_error: None,
        }
    }
}

struct TodoApp {
    store: AppStore,
    sidebar_open: bool,
    smart_view: SmartView,
    selected_tag_filter: String,
    search_query: String,

    // Startup / New Profile Modal
    show_profile_modal: bool,
    new_profile_name: String,

    // New / Edit Task Pop-up Modal
    show_task_modal: bool,
    form: TaskFormState,

    // Drag & Drop Reorder
    dragging_task_id: Option<u64>,
    drag_over_task_id: Option<u64>,
    drag_insert_after: bool,

    // Settings, Color Bands & Updates
    show_settings: bool,
    new_band_name: String,
    new_band_rgb: [u8; 3],
    new_band_hex: String,
    dev_override_unlocked: bool,
    dev_override_input: String,
    export_status: Option<String>,
    update_rx: Option<Receiver<UpdateMsg>>,
    update_status: String,
    available_update: Option<UpdateInfo>,
    updating_in_progress: bool,

    // Background & Sync Timers
    bg_texture: Option<TextureHandle>,
    bg_img_size: Option<[usize; 2]>,
    bg_loaded_path: Option<String>,
    bg_error: Option<String>,
    last_disk_sync: Instant,
    last_notif_check: Instant,
    last_known_mtime: Option<SystemTime>,
}

impl TodoApp {
    fn new(cc: &eframe::CreationContext<'_>, forced_profile: Option<String>) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
        cc.egui_ctx.set_fonts(fonts);

        let mut store = load_store();
        let show_picker = if let Some(pid) = forced_profile {
            if store.profiles.iter().any(|p| p.id == pid) {
                store.active_profile_id = pid;
            }
            false
        } else {
            store.show_profile_picker_on_start
        };

        let mtime = std::fs::metadata(data_file_path())
            .ok()
            .and_then(|m| m.modified().ok());
        let dev_in = store.dev_update_override.clone().unwrap_or_default();

        let mut app = Self {
            store,
            sidebar_open: true,
            smart_view: SmartView::All,
            selected_tag_filter: "All".into(),
            search_query: String::new(),
            show_profile_modal: show_picker,
            new_profile_name: String::new(),
            show_task_modal: false,
            form: TaskFormState::default(),
            dragging_task_id: None,
            drag_over_task_id: None,
            drag_insert_after: false,
            show_settings: false,
            new_band_name: String::new(),
            new_band_rgb: [220, 53, 69],
            new_band_hex: "#DC3545".into(),
            dev_override_unlocked: false,
            dev_override_input: dev_in,
            export_status: None,
            update_rx: None,
            update_status: format!("Current version: v{}", APP_VERSION),
            available_update: None,
            updating_in_progress: false,
            bg_texture: None,
            bg_img_size: None,
            bg_loaded_path: None,
            bg_error: None,
            last_disk_sync: Instant::now(),
            last_notif_check: Instant::now(),
            last_known_mtime: mtime,
        };
        app.sync_background_texture(&cc.egui_ctx);
        app
    }

    fn persist(&mut self) {
        save_store(&self.store);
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
                    let disk = load_store();
                    let active = self.store.active_profile_id.clone();
                    self.store.profiles = disk.profiles;
                    self.store.color_bands = disk.color_bands;
                    if self.store.profiles.iter().any(|p| p.id == active) {
                        self.store.active_profile_id = active;
                    }
                }
            }
        }
    }

    fn sync_background_texture(&mut self, ctx: &egui::Context) {
        let wanted = self.store.active_profile().bg_path.clone();
        if wanted == self.bg_loaded_path {
            return;
        }
        self.bg_loaded_path = wanted.clone();
        self.bg_texture = None;
        self.bg_img_size = None;
        self.bg_error = None;

        if let Some(path) = wanted {
            match image::open(&path) {
                Ok(img) => {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(
                        size,
                        rgba.as_flat_samples().as_slice(),
                    );
                    self.bg_texture =
                        Some(ctx.load_texture("profile_bg", color_img, TextureOptions::LINEAR));
                    self.bg_img_size = Some(size);
                }
                Err(e) => {
                    self.bg_error = Some(format!("Failed to load background: {}", e));
                }
            }
        }
    }

    fn apply_visuals(&self, ctx: &egui::Context, pal: &Palette) {
        let mut visuals = match self.store.theme_mode {
            ThemeMode::Dark => egui::Visuals::dark(),
            ThemeMode::Light => egui::Visuals::light(),
        };
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = pal.surface_solid;
        visuals.window_stroke = Stroke::new(1.0, pal.border);
        visuals.window_rounding = Rounding::same(10.0);
        visuals.selection.bg_fill = pal.accent;
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text);
        visuals.widgets.inactive.bg_fill = pal.input_bg;
        visuals.widgets.inactive.weak_bg_fill = pal.input_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text);
        visuals.widgets.hovered.bg_fill = pal.surface_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.accent);
        visuals.widgets.active.bg_fill = pal.accent;
        visuals.extreme_bg_color = pal.input_bg;
        ctx.set_visuals(visuals);
    }

    fn draw_background(&self, ctx: &egui::Context, pal: &Palette) {
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(screen, Rounding::ZERO, pal.bg);

        let prof = self.store.active_profile();
        if let (Some(tex), Some([w, h])) = (&self.bg_texture, self.bg_img_size) {
            let img_aspect = w as f32 / (h.max(1) as f32);
            let win_aspect = screen.width() / screen.height().max(1.0);
            let uv = compute_cover_uv(img_aspect, win_aspect, prof.bg_align_x, prof.bg_align_y);
            painter.image(tex.id(), screen, uv, Color32::WHITE);

            if prof.bg_dim > 0.01 {
                let alpha = (prof.bg_dim.clamp(0.0, 0.85) * 255.0) as u8;
                let c = prof.bg_dim_color;
                painter.rect_filled(
                    screen,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], alpha),
                );
            }
        }
    }

    fn ph_button(
        ui: &mut Ui,
        glyph: &str,
        tooltip: &str,
        active: bool,
        pal: &Palette,
    ) -> egui::Response {
        let size = Vec2::splat(30.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let bg = if active {
            Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 44)
        } else if resp.hovered() {
            pal.surface_hover
        } else {
            Color32::TRANSPARENT
        };
        let fg = if active {
            pal.highlight
        } else if resp.hovered() {
            pal.text
        } else {
            pal.text_muted
        };
        ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
        if active {
            ui.painter()
                .rect_stroke(rect, Rounding::same(6.0), Stroke::new(1.0, pal.accent));
        }
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(16.0),
            fg,
        );
        resp.on_hover_text(tooltip)
    }

    fn open_new_task_modal(&mut self) {
        let default_tag = self
            .store
            .active_profile()
            .tags
            .first()
            .cloned()
            .unwrap_or_else(|| "Personal".into());
        self.form = TaskFormState {
            tag: default_tag,
            ..Default::default()
        };
        self.show_task_modal = true;
    }

    fn open_edit_task_modal(&mut self, task: &Task) {
        let fmt = self.store.date_format;
        self.form = TaskFormState {
            editing_id: Some(task.id),
            title: task.title.clone(),
            description: task.description.clone(),
            tag: task.tag.clone(),
            inline_new_tag: String::new(),
            deadline_input: task
                .deadline
                .as_deref()
                .map(|d| fmt.format_iso(d))
                .unwrap_or_default(),
            completed_at_input: task
                .completed_at
                .as_deref()
                .map(|d| fmt.format_iso(d))
                .unwrap_or_default(),
            is_completed: task.completed,
            custom_band_id: task.custom_band_id.clone(),
            urls: task.urls.clone(),
            new_url_input: String::new(),
            attachments: task.attachments.clone(),
            subtasks: task.subtasks.clone(),
            new_subtask_title: String::new(),
            new_subtask_desc: String::new(),
            form_error: None,
        };
        self.show_task_modal = true;
    }

    fn paste_clipboard_image_into_form(&mut self) {
        let Ok(mut cb) = arboard::Clipboard::new() else {
            self.form.form_error = Some("Clipboard unavailable.".into());
            return;
        };
        match cb.get_image() {
            Ok(img_data) => {
                if let Some(rgba) = image::RgbaImage::from_raw(
                    img_data.width as u32,
                    img_data.height as u32,
                    img_data.bytes.into_owned(),
                ) {
                    let fname = format!("paste_{}.png", Local::now().timestamp_millis());
                    let path = attachments_dir().join(&fname);
                    if rgba.save(&path).is_ok() {
                        self.form.attachments.push(Attachment {
                            name: fname,
                            path: path.to_string_lossy().to_string(),
                        });
                        self.form.form_error = None;
                    } else {
                        self.form.form_error = Some("Could not save pasted image.".into());
                    }
                }
            }
            Err(_) => {
                self.form.form_error = Some("No image found in clipboard.".into());
            }
        }
    }

    fn render_task_modal(&mut self, ctx: &egui::Context, pal: &Palette) {
        if !self.show_task_modal {
            return;
        }
        // Support Ctrl+V image paste while modal is open
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::V)) {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                if cb.get_image().is_ok() {
                    self.paste_clipboard_image_into_form();
                }
            }
        }

        let mut open = self.show_task_modal;
        let mut submit_clicked = false;
        let modal_title = if self.form.editing_id.is_some() {
            "Edit Task"
        } else {
            "New Task"
        };

        egui::Window::new(modal_title)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(410.0)
            .max_height(ctx.screen_rect().height() - 48.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // Title with explicit character counter
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Title").strong().size(12.5));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}/{}",
                                    self.form.title.chars().count(),
                                    MAX_TITLE_LEN
                                ))
                                .size(11.0)
                                .color(pal.text_muted),
                            );
                        });
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut self.form.title)
                            .char_limit(MAX_TITLE_LEN)
                            .hint_text("Enter task title...")
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(6.0);

                    // Description with explicit character counter
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Description").strong().size(12.5));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}/{}",
                                    self.form.description.chars().count(),
                                    MAX_DESC_LEN
                                ))
                                .size(11.0)
                                .color(pal.text_muted),
                            );
                        });
                    });
                    ui.add(
                        egui::TextEdit::multiline(&mut self.form.description)
                            .char_limit(MAX_DESC_LEN)
                            .hint_text("Task details (optional)...")
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(8.0);

                    // Deadline + Optional Completed Date (locked unless completed)
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{} Deadline:", ph::CALENDAR))
                                .size(12.5)
                                .color(pal.text_muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.form.deadline_input)
                                .hint_text(self.store.date_format.label())
                                .desired_width(210.0),
                        );
                    });

                    if self.form.is_completed {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Completed Date:")
                                    .size(12.5)
                                    .color(pal.highlight),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.completed_at_input)
                                    .hint_text(self.store.date_format.label())
                                    .desired_width(190.0),
                            );
                        });
                    }
                    ui.add_space(8.0);

                    // Tag Dropdown (with inline "+ Create Tag" directly inside the dropdown) + Color Band
                    ui.horizontal(|ui| {
                        ui.label("Tag:");
                        let mut tags_snapshot = self.store.active_profile().tags.clone();
                        let mut created_tag: Option<String> = None;

                        egui::ComboBox::from_id_salt("modal_tag_dropdown")
                            .width(130.0)
                            .selected_text(&self.form.tag)
                            .show_ui(ui, |ui| {
                                for t in &tags_snapshot {
                                    ui.selectable_value(&mut self.form.tag, t.clone(), t);
                                }
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.form.inline_new_tag)
                                            .hint_text("New tag...")
                                            .desired_width(86.0),
                                    );
                                    if ui.button(ph::PLUS).clicked() {
                                        let clean = self.form.inline_new_tag.trim().to_string();
                                        if !clean.is_empty() {
                                            created_tag = Some(clean);
                                            self.form.inline_new_tag.clear();
                                        }
                                    }
                                });
                            });
                        if let Some(new_t) = created_tag {
                            if !tags_snapshot.contains(&new_t) {
                                tags_snapshot.push(new_t.clone());
                                self.store.active_profile_mut().tags = tags_snapshot;
                                self.persist();
                            }
                            self.form.tag = new_t;
                        }

                        ui.add_space(6.0);
                        ui.label("Band:");
                        let selected_band_label = self
                            .form
                            .custom_band_id
                            .as_deref()
                            .and_then(|id| self.store.color_bands.iter().find(|b| b.id == id))
                            .map(|b| b.name.as_str())
                            .unwrap_or("Auto (Status)");

                        egui::ComboBox::from_id_salt("modal_band_dropdown")
                            .width(135.0)
                            .selected_text(selected_band_label)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.form.custom_band_id,
                                    None,
                                    "Auto (Status)",
                                );
                                for b in &self.store.color_bands {
                                    let col = Color32::from_rgb(b.rgb[0], b.rgb[1], b.rgb[2]);
                                    ui.selectable_value(
                                        &mut self.form.custom_band_id,
                                        Some(b.id.clone()),
                                        egui::RichText::new(&b.name).color(col),
                                    );
                                }
                            });
                    });

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // Clickable URLs (2048 chars room)
                    ui.label(
                        egui::RichText::new(format!("{} Links / URLs (max {} chars)", ph::LINK, MAX_URL_LEN))
                            .strong()
                            .size(12.5),
                    );
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.form.new_url_input)
                                .char_limit(MAX_URL_LEN)
                                .hint_text("https://...")
                                .desired_width(ui.available_width() - 42.0),
                        );
                        if ui.button(ph::PLUS).on_hover_text("Add URL").clicked() {
                            let u = self.form.new_url_input.trim().to_string();
                            if !u.is_empty() {
                                self.form.urls.push(truncate_chars(&u, MAX_URL_LEN));
                                self.form.new_url_input.clear();
                            }
                        }
                    });
                    let mut rm_url: Option<usize> = None;
                    for (i, u) in self.form.urls.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.link(truncate_chars(u, 44)).clicked() {
                                let _ = open::that(u);
                            }
                            if ui.small_button(ph::X).clicked() {
                                rm_url = Some(i);
                            }
                        });
                    }
                    if let Some(i) = rm_url {
                        self.form.urls.remove(i);
                    }

                    ui.add_space(6.0);
                    // Attachments (File Picker + Ctrl+V Clipboard Paste)
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{} Attachments", ph::PAPERCLIP))
                                .strong()
                                .size(12.5),
                        );
                        if ui.button("Attach File...").clicked() {
                            if let Some(path) = rfd::FileDialog::new().pick_file() {
                                let name = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_else(|| "file".into());
                                self.form.attachments.push(Attachment {
                                    name,
                                    path: path.to_string_lossy().to_string(),
                                });
                            }
                        }
                        if ui
                            .button("Paste Image (Ctrl+V)")
                            .on_hover_text("Or press Ctrl+V anywhere in this window")
                            .clicked()
                        {
                            self.paste_clipboard_image_into_form();
                        }
                    });
                    let mut rm_att: Option<usize> = None;
                    for (i, att) in self.form.attachments.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.link(&att.name).clicked() {
                                let _ = open::that(&att.path);
                            }
                            if ui.small_button(ph::X).clicked() {
                                rm_att = Some(i);
                            }
                        });
                    }
                    if let Some(i) = rm_att {
                        self.form.attachments.remove(i);
                    }

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // Subtasks (Hard Cap: 25)
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "Subtasks ({}/{})",
                                self.form.subtasks.len(),
                                MAX_SUBTASKS
                            ))
                            .strong()
                            .size(12.5),
                        );
                    });
                    if self.form.subtasks.len() < MAX_SUBTASKS {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.new_subtask_title)
                                    .char_limit(MAX_SUBTASK_TITLE_LEN)
                                    .hint_text("Subtask title (max 100)...")
                                    .desired_width(ui.available_width() - 42.0),
                            );
                            if ui.button(ph::PLUS).on_hover_text("Add subtask").clicked() {
                                let st_t = self.form.new_subtask_title.trim().to_string();
                                if !st_t.is_empty() {
                                    let nid = self
                                        .form
                                        .subtasks
                                        .iter()
                                        .map(|s| s.id)
                                        .max()
                                        .unwrap_or(0)
                                        + 1;
                                    self.form.subtasks.push(Subtask {
                                        id: nid,
                                        title: truncate_chars(&st_t, MAX_SUBTASK_TITLE_LEN),
                                        description: truncate_chars(
                                            self.form.new_subtask_desc.trim(),
                                            MAX_SUBTASK_DESC_LEN,
                                        ),
                                        completed: false,
                                    });
                                    self.form.new_subtask_title.clear();
                                    self.form.new_subtask_desc.clear();
                                }
                            }
                        });
                        ui.add(
                            egui::TextEdit::singleline(&mut self.form.new_subtask_desc)
                                .char_limit(MAX_SUBTASK_DESC_LEN)
                                .hint_text("Subtask description (optional, max 300)...")
                                .desired_width(f32::INFINITY),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("Maximum 25 subtasks reached.")
                                .size(11.5)
                                .color(pal.highlight),
                        );
                    }

                    let mut rm_st: Option<usize> = None;
                    for (i, st) in self.form.subtasks.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut st.completed, &st.title);
                            if ui.small_button(ph::X).clicked() {
                                rm_st = Some(i);
                            }
                        });
                    }
                    if let Some(i) = rm_st {
                        self.form.subtasks.remove(i);
                    }

                    if let Some(err) = &self.form.form_error {
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(err).color(Color32::from_rgb(230, 80, 80)));
                    }

                    ui.add_space(10.0);
                    // Send-icon-only Submit Button (no text inside, not triggered by Enter key)
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let btn_size = Vec2::new(48.0, 32.0);
                        let (rect, resp) = ui.allocate_exact_size(btn_size, Sense::click());
                        ui.painter().rect_filled(rect, Rounding::same(7.0), pal.accent);
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            ph::PAPER_PLANE_RIGHT,
                            FontId::proportional(17.0),
                            Color32::WHITE,
                        );
                        if resp.on_hover_text("Save task to list").clicked() {
                            submit_clicked = true;
                        }
                    });
                });
            });

        if submit_clicked {
            let clean_title = self.form.title.trim();
            if clean_title.is_empty() {
                self.form.form_error = Some("Title is required.".into());
                return;
            }
            let fmt = self.store.date_format;
            let parsed_dl = if self.form.deadline_input.trim().is_empty() {
                None
            } else {
                match fmt.parse_user_input(&self.form.deadline_input) {
                    Some(v) => Some(v),
                    None => {
                        self.form.form_error = Some(format!(
                            "Invalid deadline format. Expected e.g. {}",
                            fmt.label()
                        ));
                        return;
                    }
                }
            };

            let parsed_completed_at = if self.form.is_completed
                && !self.form.completed_at_input.trim().is_empty()
            {
                fmt.parse_user_input(&self.form.completed_at_input)
            } else {
                None
            };

            let prof = self.store.active_profile_mut();
            if let Some(eid) = self.form.editing_id {
                if let Some(t) = prof.tasks.iter_mut().find(|t| t.id == eid) {
                    t.title = truncate_chars(clean_title, MAX_TITLE_LEN);
                    t.description = truncate_chars(self.form.description.trim(), MAX_DESC_LEN);
                    t.tag = self.form.tag.clone();
                    t.deadline = parsed_dl;
                    if t.completed && parsed_completed_at.is_some() {
                        t.completed_at = parsed_completed_at;
                    }
                    t.custom_band_id = self.form.custom_band_id.clone();
                    t.urls = self.form.urls.clone();
                    t.attachments = self.form.attachments.clone();
                    t.subtasks = self.form.subtasks.clone();
                    t.notified_before = false;
                    t.notified_at = false;
                }
            } else {
                let id = prof.next_id;
                prof.next_id += 1;
                prof.tasks.insert(
                    0,
                    Task {
                        id,
                        title: truncate_chars(clean_title, MAX_TITLE_LEN),
                        description: truncate_chars(self.form.description.trim(), MAX_DESC_LEN),
                        tag: self.form.tag.clone(),
                        completed: false,
                        created_at: Local::now().to_rfc3339(),
                        deadline: parsed_dl,
                        completed_at: None,
                        custom_band_id: self.form.custom_band_id.clone(),
                        urls: self.form.urls.clone(),
                        attachments: self.form.attachments.clone(),
                        subtasks: self.form.subtasks.clone(),
                        notified_before: false,
                        notified_at: false,
                    },
                );
            }
            self.show_task_modal = false;
            self.persist();
        } else {
            self.show_task_modal = open;
        }
    }

    fn render_profile_modal(&mut self, ctx: &egui::Context, pal: &Palette) {
        if !self.show_profile_modal {
            return;
        }
        let mut open = self.show_profile_modal;
        egui::Window::new("Select or Create Checklist Profile")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(340.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("Choose an existing workspace or start a clean canvas:")
                        .size(12.5)
                        .color(pal.text_muted),
                );
                ui.add_space(6.0);

                let profiles_snap: Vec<(String, String, usize)> = self
                    .store
                    .profiles
                    .iter()
                    .map(|p| (p.id.clone(), p.name.clone(), p.tasks.len()))
                    .collect();

                for (pid, pname, count) in profiles_snap {
                    let active = pid == self.store.active_profile_id;
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(active, format!("{}  ({} tasks)", pname, count))
                            .clicked()
                        {
                            self.store.active_profile_id = pid.clone();
                            self.selected_tag_filter = "All".into();
                            self.show_profile_modal = false;
                            self.persist();
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .small_button(ph::ARROW_SQUARE_OUT)
                                .on_hover_text("Open in a separate window")
                                .clicked()
                            {
                                if let Ok(exe) = std::env::current_exe() {
                                    let _ = std::process::Command::new(exe)
                                        .args(["--profile", &pid])
                                        .spawn();
                                }
                            }
                        });
                    });
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_profile_name)
                            .hint_text("New checklist name...")
                            .desired_width(210.0),
                    );
                    if ui.button("Create").clicked() {
                        let clean = self.new_profile_name.trim().to_string();
                        if !clean.is_empty() {
                            let pid = format!("profile_{}", Local::now().timestamp_millis());
                            self.store
                                .profiles
                                .push(ProfileData::new(pid.clone(), clean));
                            self.store.active_profile_id = pid;
                            self.new_profile_name.clear();
                            self.selected_tag_filter = "All".into();
                            self.show_profile_modal = false;
                            self.persist();
                        }
                    }
                });

                ui.add_space(6.0);
                if ui
                    .checkbox(
                        &mut self.store.show_profile_picker_on_start,
                        "Show profile picker on startup",
                    )
                    .changed()
                {
                    self.persist();
                }
            });
        self.show_profile_modal = open;
    }

    fn render_task_card(
        &mut self,
        ui: &mut Ui,
        task: &Task,
        pal: &Palette,
        allow_toggle: bool,
        allow_drag: bool,
        tile_size: Option<Vec2>,
        actions: &mut Vec<TaskAction>,
    ) {
        let is_grid = tile_size.is_some();
        let is_detailed = self.store.density == DensityMode::Detailed;
        let is_dragging = self.dragging_task_id == Some(task.id);
        let band = task.effective_band(&self.store.color_bands).clone();
        let band_col = Color32::from_rgb(band.rgb[0], band.rgb[1], band.rgb[2]);
        let date_fmt = self.store.date_format;

        let card_resp = Frame::none()
            .fill(pal.surface)
            .stroke(Stroke::new(
                if is_dragging { 1.6 } else { 1.0 },
                if is_dragging { pal.highlight } else { pal.border },
            ))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::symmetric(8.0, 9.0))
            .show(ui, |ui| {
                if let Some(sz) = tile_size {
                    ui.set_min_size(sz);
                    ui.set_max_size(sz);
                } else {
                    ui.set_width(ui.available_width());
                }

                // Left color-band bar
                let bar_rect = Rect::from_min_size(
                    Pos2::new(ui.min_rect().left() - 8.0, ui.min_rect().top() - 4.0),
                    Vec2::new(3.5, if is_grid { 36.0 } else { 24.0 }),
                );
                ui.painter()
                    .rect_filled(bar_rect, Rounding::same(2.0), band_col);

                ui.horizontal_top(|ui| {
                    if allow_drag {
                        let g = ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new(ph::DOTS_SIX_VERTICAL)
                                        .size(15.0)
                                        .color(pal.text_muted),
                                )
                                .sense(Sense::click_and_drag()),
                            )
                            .on_hover_text("Drag to reorder");
                        if g.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::Grab);
                        }
                        if g.drag_started() {
                            self.dragging_task_id = Some(task.id);
                        }
                    }

                    // Checkbox with smooth animation
                    let chk_sense = if allow_toggle {
                        Sense::click()
                    } else {
                        Sense::hover()
                    };
                    let (crect, cresp) = ui.allocate_exact_size(Vec2::splat(20.0), chk_sense);
                    let anim_t = ui.ctx().animate_bool_with_time(
                        Id::new(("chk", task.id)),
                        task.completed,
                        0.15,
                    );
                    if anim_t > 0.01 {
                        let base = if allow_toggle { band_col } else { pal.text_muted };
                        ui.painter().circle_filled(
                            crect.center(),
                            8.5 * (0.7 + 0.3 * anim_t),
                            Color32::from_rgba_unmultiplied(
                                base.r(),
                                base.g(),
                                base.b(),
                                (255.0 * anim_t) as u8,
                            ),
                        );
                        if anim_t > 0.5 {
                            ui.painter().text(
                                crect.center(),
                                egui::Align2::CENTER_CENTER,
                                ph::CHECK,
                                FontId::proportional(11.0),
                                Color32::WHITE,
                            );
                        }
                    } else {
                        ui.painter().circle_stroke(
                            crect.center(),
                            8.5,
                            Stroke::new(
                                1.5,
                                if cresp.hovered() && allow_toggle {
                                    pal.highlight
                                } else {
                                    pal.text_muted
                                },
                            ),
                        );
                    }
                    if allow_toggle && cresp.clicked() {
                        actions.push(TaskAction::Toggle(task.id));
                    }

                    // Title + Metadata + Subtasks + Links
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 86.0).max(60.0));
                        ui.horizontal_wrapped(|ui| {
                            let mut rt = egui::RichText::new(&task.title)
                                .size(14.0)
                                .color(if task.completed { pal.text_muted } else { pal.text });
                            if task.completed {
                                rt = rt.strikethrough();
                            }
                            ui.label(rt);
                        });

                        // Secondary metadata line (Microsoft To Do style)
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                egui::RichText::new(&task.tag)
                                    .size(11.0)
                                    .color(pal.tag_text),
                            );
                            if let Some(dl) = &task.deadline {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} {}",
                                        ph::CALENDAR,
                                        date_fmt.format_iso(dl)
                                    ))
                                    .size(11.0)
                                    .color(if task.is_overdue() {
                                        Color32::from_rgb(235, 95, 85)
                                    } else {
                                        pal.text_muted
                                    }),
                                );
                            }
                            if !task.subtasks.is_empty() {
                                let done_st = task.subtasks.iter().filter(|s| s.completed).count();
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{}/{} steps",
                                        done_st,
                                        task.subtasks.len()
                                    ))
                                    .size(11.0)
                                    .color(pal.text_muted),
                                );
                            }
                            if !task.attachments.is_empty() {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} {}",
                                        ph::PAPERCLIP,
                                        task.attachments.len()
                                    ))
                                    .size(11.0)
                                    .color(pal.text_muted),
                                );
                            }
                        });

                        if is_detailed {
                            if !task.description.is_empty() {
                                ui.add_space(2.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&task.description)
                                            .size(12.0)
                                            .color(pal.text_muted),
                                    )
                                    .wrap(),
                                );
                            }
                            if !task.urls.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    for u in &task.urls {
                                        if ui
                                            .link(
                                                egui::RichText::new(format!(
                                                    "{} {}",
                                                    ph::LINK,
                                                    truncate_chars(u, 28)
                                                ))
                                                .size(11.0),
                                            )
                                            .clicked()
                                        {
                                            let _ = open::that(u);
                                        }
                                    }
                                });
                            }
                            if !task.subtasks.is_empty() && !is_grid {
                                ui.add_space(2.0);
                                for st in &task.subtasks {
                                    ui.horizontal(|ui| {
                                        let mut checked = st.completed;
                                        if ui
                                            .add_enabled(
                                                allow_toggle,
                                                egui::Checkbox::new(&mut checked, &st.title),
                                            )
                                            .changed()
                                        {
                                            actions.push(TaskAction::ToggleSubtask(task.id, st.id));
                                        }
                                    });
                                }
                            }
                        }
                    });

                    // Right-side actions + right `:::` drag handle
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        if allow_drag {
                            let g = ui
                                .add(
                                    egui::Label::new(
                                        egui::RichText::new(ph::DOTS_SIX_VERTICAL)
                                            .size(15.0)
                                            .color(pal.text_muted),
                                    )
                                    .sense(Sense::click_and_drag()),
                                )
                                .on_hover_text("Drag to reorder");
                            if g.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::Grab);
                            }
                            if g.drag_started() {
                                self.dragging_task_id = Some(task.id);
                            }
                        }
                        if Self::ph_button(ui, ph::TRASH, "Delete", false, pal).clicked() {
                            actions.push(TaskAction::Delete(task.id));
                        }
                        if Self::ph_button(ui, ph::PENCIL_SIMPLE, "Edit", false, pal).clicked() {
                            actions.push(TaskAction::Edit(task.id));
                        }
                    });
                });
            })
            .response;

        if allow_drag {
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
                            let stroke = Stroke::new(2.5, pal.highlight);
                            if is_grid {
                                let x = if after {
                                    card_resp.rect.right() + 3.0
                                } else {
                                    card_resp.rect.left() - 3.0
                                };
                                ui.painter().line_segment(
                                    [
                                        Pos2::new(x, card_resp.rect.top()),
                                        Pos2::new(x, card_resp.rect.bottom()),
                                    ],
                                    stroke,
                                );
                            } else {
                                let y = if after {
                                    card_resp.rect.bottom() + 3.0
                                } else {
                                    card_resp.rect.top() - 3.0
                                };
                                ui.painter().line_segment(
                                    [
                                        Pos2::new(card_resp.rect.left(), y),
                                        Pos2::new(card_resp.rect.right(), y),
                                    ],
                                    stroke,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    fn render_task_collection(
        &mut self,
        ui: &mut Ui,
        tasks: &[Task],
        pal: &Palette,
        allow_toggle: bool,
        allow_drag: bool,
        actions: &mut Vec<TaskAction>,
    ) {
        match self.store.layout {
            LayoutMode::List => {
                for task in tasks {
                    self.render_task_card(ui, task, pal, allow_toggle, allow_drag, None, actions);
                    ui.add_space(6.0);
                }
            }
            LayoutMode::Grid => {
                let avail_w = ui.available_width().max(260.0);
                let gap = 10.0;
                let cols = ((avail_w + gap) / 210.0).floor().max(2.0) as usize;
                let tile_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32) - 16.0;
                let tile_h = if self.store.density == DensityMode::Detailed {
                    142.0
                } else {
                    82.0
                };
                let tile_sz = Vec2::new(tile_w.max(115.0), tile_h);

                for row in tasks.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for task in row {
                            self.render_task_card(
                                ui,
                                task,
                                pal,
                                allow_toggle,
                                allow_drag,
                                Some(tile_sz),
                                actions,
                            );
                        }
                    });
                    ui.add_space(gap);
                }
            }
        }
    }

    fn render_settings_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        if !self.show_settings {
            return;
        }
        let mut open = self.show_settings;
        let mut changed = false;

        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(420.0)
            .max_height(ctx.screen_rect().height() - 56.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // ---- Themes & Custom Palette ----
                    ui.label(egui::RichText::new("Themes & Layout").strong().size(14.0));
                    ui.horizontal_wrapped(|ui| {
                        for (preset, name) in [
                            (ThemePreset::ObsidianCharcoal, "Obsidian"),
                            (ThemePreset::FluentSlate, "Fluent Slate"),
                            (ThemePreset::NordMist, "Nord Mist"),
                            (ThemePreset::Custom, "Custom"),
                        ] {
                            if ui
                                .selectable_label(self.store.theme_preset == preset, name)
                                .clicked()
                            {
                                self.store.theme_preset = preset;
                                changed = true;
                            }
                        }
                    });
                    if self.store.theme_preset == ThemePreset::Custom {
                        ui.horizontal(|ui| {
                            ui.label("BG:");
                            if ui.color_edit_button_srgb(&mut self.store.custom_theme.bg).changed() {
                                changed = true;
                            }
                            ui.label("Card:");
                            if ui
                                .color_edit_button_srgb(&mut self.store.custom_theme.surface)
                                .changed()
                            {
                                changed = true;
                            }
                            ui.label("Accent:");
                            if ui
                                .color_edit_button_srgb(&mut self.store.custom_theme.accent)
                                .changed()
                            {
                                changed = true;
                            }
                        });
                    }

                    // ---- Date Format ----
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Date Format:");
                        egui::ComboBox::from_id_salt("date_fmt_combo")
                            .selected_text(self.store.date_format.label())
                            .show_ui(ui, |ui| {
                                for preset in [
                                    DateFormatPreset::DayMonYear,
                                    DateFormatPreset::YearMonDay,
                                    DateFormatPreset::MonDayYear,
                                    DateFormatPreset::DayMonthYr,
                                ] {
                                    if ui
                                        .selectable_value(
                                            &mut self.store.date_format,
                                            preset,
                                            preset.label(),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                    });

                    if ui
                        .checkbox(
                            &mut self.store.show_completed_in_main,
                            "Show completed tasks in main list",
                        )
                        .changed()
                    {
                        changed = true;
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // ---- Notifications ----
                    ui.label(
                        egui::RichText::new(format!("{} Notifications", ph::BELL))
                            .strong()
                            .size(14.0),
                    );
                    if ui
                        .checkbox(&mut self.store.notifications_enabled, "Enable deadline alerts")
                        .changed()
                    {
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Notify before deadline (minutes):");
                        if ui
                            .add(egui::DragValue::new(&mut self.store.notify_before_minutes).range(1..=1440))
                            .changed()
                        {
                            changed = true;
                        }
                    });

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // ---- Custom Color Bands ----
                    ui.label(egui::RichText::new("Status & Custom Color Bands").strong().size(14.0));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_band_name)
                                .hint_text("e.g. VERY VERY URGENT")
                                .desired_width(155.0),
                        );
                        ui.color_edit_button_srgb(&mut self.new_band_rgb);
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.new_band_hex)
                                    .desired_width(68.0),
                            )
                            .changed()
                        {
                            let h = self.new_band_hex.trim().trim_start_matches('#');
                            if h.len() == 6 {
                                if let (Ok(r), Ok(g), Ok(b)) = (
                                    u8::from_str_radix(&h[0..2], 16),
                                    u8::from_str_radix(&h[2..4], 16),
                                    u8::from_str_radix(&h[4..6], 16),
                                ) {
                                    self.new_band_rgb = [r, g, b];
                                }
                            }
                        }
                        if ui.button("Add").clicked() && !self.new_band_name.trim().is_empty() {
                            self.store.color_bands.push(ColorBand {
                                id: format!("custom_{}", Local::now().timestamp_millis()),
                                name: self.new_band_name.trim().to_string(),
                                rgb: self.new_band_rgb,
                                is_builtin: false,
                            });
                            self.new_band_name.clear();
                            changed = true;
                        }
                    });

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // ---- Export JSON & Protected Updates ----
                    ui.horizontal(|ui| {
                        if ui
                            .button(format!("{} Export Tasks (JSON)", ph::DOWNLOAD_SIMPLE))
                            .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name("TODO_export.json")
                                .add_filter("JSON", &["json"])
                                .save_file()
                            {
                                let prof = self.store.active_profile();
                                if let Ok(js) = build_export_json(
                                    &prof.tasks,
                                    &self.store.color_bands,
                                    self.store.date_format,
                                ) {
                                    self.export_status = match std::fs::write(&path, js) {
                                        Ok(_) => Some(format!("Exported {} tasks.", prof.tasks.len())),
                                        Err(e) => Some(format!("Export failed: {}", e)),
                                    };
                                }
                            }
                        }
                        let busy = self.update_rx.is_some() || self.updating_in_progress;
                        if ui
                            .add_enabled(!busy, egui::Button::new("Check for Updates"))
                            .clicked()
                        {
                            self.update_status = "Checking GitHub releases...".into();
                            self.available_update = None;
                            self.update_rx = Some(spawn_check_update(self.store.update_endpoint()));
                        }
                    });
                    if let Some(st) = &self.export_status {
                        ui.label(egui::RichText::new(st).size(11.5).color(pal.highlight));
                    }
                    if let Some(info) = self.available_update.clone() {
                        if ui
                            .button(format!("Install Update v{} & Relaunch", info.version))
                            .clicked()
                        {
                            self.updating_in_progress = true;
                            self.update_status = format!("Downloading v{}...", info.version);
                            self.update_rx = Some(spawn_download_and_stage(info.download_url));
                        }
                    }
                    ui.label(
                        egui::RichText::new(&self.update_status)
                            .size(11.5)
                            .color(pal.text_muted),
                    );

                    // Locked developer-only update URL override (never exposed to normal users)
                    ui.collapsing("Advanced (Developer Only)", |ui| {
                        ui.checkbox(
                            &mut self.dev_override_unlocked,
                            "Unlock custom update endpoint",
                        );
                        if self.dev_override_unlocked {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.dev_override_input)
                                    .hint_text("Leave blank for official mibrahimzia/todo-desktop releases")
                                    .desired_width(f32::INFINITY),
                            );
                            if ui.button("Save Override").clicked() {
                                self.store.dev_update_override =
                                    if self.dev_override_input.trim().is_empty() {
                                        None
                                    } else {
                                        Some(self.dev_override_input.trim().to_string())
                                    };
                                changed = true;
                            }
                        }
                    });

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // ---- Background, Aspect-Ratio Focal Preview & Custom Colored Dim Overlay ----
                    ui.label(
                        egui::RichText::new("Background & Dim Overlay")
                            .strong()
                            .size(14.0),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Choose Image...").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                                .pick_file()
                            {
                                let prof = self.store.active_profile_mut();
                                prof.bg_path = Some(path.to_string_lossy().to_string());
                                prof.bg_align_x = 0.5;
                                prof.bg_align_y = 0.5;
                                changed = true;
                            }
                        }
                        if self.store.active_profile().bg_path.is_some()
                            && ui.button("Clear").clicked()
                        {
                            self.store.active_profile_mut().bg_path = None;
                            changed = true;
                        }
                        ui.label("Dim Color:");
                        if ui
                            .color_edit_button_srgb(&mut self.store.active_profile_mut().bg_dim_color)
                            .changed()
                        {
                            changed = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Dim Opacity:");
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.store.active_profile_mut().bg_dim,
                                    0.0..=0.85,
                                )
                                .show_value(false),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    });

                    if let (Some(tex), Some([w, h])) = (&self.bg_texture, self.bg_img_size) {
                        let img_aspect = w as f32 / (h.max(1) as f32);
                        let max_w = ui.available_width().min(340.0);
                        let max_h = 180.0;
                        let (pw, ph) = if max_w / max_h > img_aspect {
                            (max_h * img_aspect, max_h)
                        } else {
                            (max_w, max_w / img_aspect)
                        };
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(pw, ph), Sense::click_and_drag());
                        if resp.clicked() || resp.dragged() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                let prof = self.store.active_profile_mut();
                                prof.bg_align_x =
                                    ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                                prof.bg_align_y =
                                    ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
                                changed = true;
                            }
                        }
                        let prof = self.store.active_profile();
                        let p = ui.painter();
                        p.image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        let to_prev = |uv: Rect| -> Rect {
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
                        p.rect_stroke(
                            to_prev(compute_cover_uv(
                                img_aspect,
                                9.0 / 16.0,
                                prof.bg_align_x,
                                prof.bg_align_y,
                            )),
                            Rounding::ZERO,
                            Stroke::new(2.0, pal.accent),
                        );
                        let screen = ctx.screen_rect();
                        p.rect_stroke(
                            to_prev(compute_cover_uv(
                                img_aspect,
                                screen.width() / screen.height().max(1.0),
                                prof.bg_align_x,
                                prof.bg_align_y,
                            )),
                            Rounding::ZERO,
                            Stroke::new(2.0, pal.highlight),
                        );
                    }
                });
            });

        self.show_settings = open;
        if changed {
            self.persist();
            self.sync_background_texture(ctx);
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
                UpdateMsg::ReadyToInstall(staged) => {
                    if let Err(e) = apply_staged_update_and_relaunch(&staged) {
                        self.update_status = format!("Failed to relaunch update: {}", e);
                    }
                }
            }
        }
    }
}

impl eframe::App for TodoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_from_disk_if_external_change();
        self.sync_background_texture(ctx);
        self.poll_update_channel();

        if self.last_notif_check.elapsed() >= Duration::from_secs(20) {
            self.last_notif_check = Instant::now();
            if check_and_fire_notifications(&mut self.store) {
                self.persist();
            }
        }

        let pal = Palette::build(
            self.store.theme_preset,
            self.store.theme_mode,
            &self.store.custom_theme,
            self.bg_texture.is_some(),
        );
        self.apply_visuals(ctx, &pal);
        self.draw_background(ctx, &pal);

        let mut actions: Vec<TaskAction> = Vec::new();
        let mut dirty = false;
        self.drag_over_task_id = None;

        // ---- Left Collapsible Sidebar (Microsoft To Do inspired) ----
        let show_sidebar = self.sidebar_open && ctx.screen_rect().width() >= 540.0;
        if show_sidebar {
            egui::SidePanel::left("left_sidebar")
                .resizable(false)
                .default_width(220.0)
                .frame(
                    Frame::none()
                        .fill(pal.sidebar_bg)
                        .stroke(Stroke::new(1.0, pal.border))
                        .inner_margin(Margin::symmetric(10.0, 12.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let (lrect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                        draw_brand_logo(ui.painter(), lrect, pal.text, pal.highlight);
                        ui.label(egui::RichText::new("TODO").strong().size(17.0));
                    });
                    ui.add_space(8.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search_query)
                            .hint_text("Search tasks...")
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(10.0);

                    for (sv, label, glyph) in [
                        (SmartView::All, "All Tasks", ph::LIST),
                        (SmartView::Deadlines, "Planned", ph::CALENDAR),
                        (SmartView::Urgent, "Urgent", ph::BELL),
                    ] {
                        let sel = self.smart_view == sv && self.selected_tag_filter == "All";
                        if ui
                            .selectable_label(sel, format!("{}  {}", glyph, label))
                            .clicked()
                        {
                            self.smart_view = sv;
                            self.selected_tag_filter = "All".into();
                        }
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("PROFILES")
                            .size(11.0)
                            .color(pal.text_muted),
                    );
                    let profs: Vec<(String, String)> = self
                        .store
                        .profiles
                        .iter()
                        .map(|p| (p.id.clone(), p.name.clone()))
                        .collect();
                    for (pid, pname) in profs {
                        let sel = pid == self.store.active_profile_id;
                        if ui.selectable_label(sel, &pname).clicked() {
                            self.store.active_profile_id = pid;
                            self.selected_tag_filter = "All".into();
                            dirty = true;
                        }
                    }

                    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                        if ui
                            .button(format!("{} New Window / Profile", ph::PLUS))
                            .clicked()
                        {
                            self.show_profile_modal = true;
                        }
                    });
                });
        }

        // ---- Top Header ----
        egui::TopBottomPanel::top("top_header")
            .frame(
                Frame::none()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.border))
                    .inner_margin(Margin::symmetric(12.0, 9.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if Self::ph_button(ui, ph::SIDEBAR, "Toggle Sidebar", self.sidebar_open, &pal)
                        .clicked()
                    {
                        self.sidebar_open = !self.sidebar_open;
                    }
                    let prof_name = self.store.active_profile().name.clone();
                    ui.label(egui::RichText::new(prof_name).strong().size(18.0));

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if Self::ph_button(ui, ph::GEAR, "Settings", self.show_settings, &pal)
                            .clicked()
                        {
                            self.show_settings = !self.show_settings;
                        }
                        let (t_glyph, t_tip) = match self.store.theme_mode {
                            ThemeMode::Dark => (ph::SUN, "Light mode"),
                            ThemeMode::Light => (ph::MOON, "Dark mode"),
                        };
                        if Self::ph_button(ui, t_glyph, t_tip, false, &pal).clicked() {
                            self.store.theme_mode = match self.store.theme_mode {
                                ThemeMode::Dark => ThemeMode::Light,
                                ThemeMode::Light => ThemeMode::Dark,
                            };
                            dirty = true;
                        }
                        if Self::ph_button(
                            ui,
                            ph::ROWS,
                            "Toggle Compact / Detailed",
                            self.store.density == DensityMode::Detailed,
                            &pal,
                        )
                        .clicked()
                        {
                            self.store.density = match self.store.density {
                                DensityMode::Compact => DensityMode::Detailed,
                                DensityMode::Detailed => DensityMode::Compact,
                            };
                            dirty = true;
                        }
                        let lay_glyph = match self.store.layout {
                            LayoutMode::List => ph::SQUARES_FOUR,
                            LayoutMode::Grid => ph::LIST,
                        };
                        if Self::ph_button(
                            ui,
                            lay_glyph,
                            "Switch List / Large Tiles",
                            self.store.layout == LayoutMode::Grid,
                            &pal,
                        )
                        .clicked()
                        {
                            self.store.layout = match self.store.layout {
                                LayoutMode::List => LayoutMode::Grid,
                                LayoutMode::Grid => LayoutMode::List,
                            };
                            dirty = true;
                        }

                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(format!("{} New", ph::PLUS))
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(pal.accent)
                                .rounding(Rounding::same(6.0)),
                            )
                            .clicked()
                        {
                            self.open_new_task_modal();
                        }
                    });
                });

                ui.add_space(6.0);
                // Tag Filter Strip
                egui::ScrollArea::horizontal()
                    .id_salt("tag_strip")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let mut tags = vec!["All".to_string()];
                            tags.extend(self.store.active_profile().tags.iter().cloned());
                            for tag in tags {
                                let sel = self.selected_tag_filter == tag;
                                if ui
                                    .add(
                                        egui::Button::new(egui::RichText::new(&tag).size(12.0).color(
                                            if sel { Color32::WHITE } else { pal.text_muted },
                                        ))
                                        .fill(if sel { pal.accent } else { pal.input_bg })
                                        .rounding(Rounding::same(6.0)),
                                    )
                                    .clicked()
                                {
                                    self.selected_tag_filter = tag;
                                }
                            }
                        });
                    });
            });

        // ---- Center Canvas ----
        egui::CentralPanel::default()
            .frame(Frame::none().inner_margin(Margin::symmetric(14.0, 12.0)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let q = self.search_query.trim().to_lowercase();
                    let all_tasks = self.store.active_profile().tasks.clone();
                    let matches = |t: &&Task| -> bool {
                        let tag_ok = self.selected_tag_filter == "All"
                            || t.tag == self.selected_tag_filter;
                        let view_ok = match self.smart_view {
                            SmartView::All => true,
                            SmartView::Deadlines => t.deadline.is_some(),
                            SmartView::Urgent => {
                                t.custom_band_id.as_deref() == Some("urgent") || t.is_overdue()
                            }
                        };
                        let search_ok = q.is_empty()
                            || t.title.to_lowercase().contains(&q)
                            || t.description.to_lowercase().contains(&q);
                        tag_ok && view_ok && search_ok
                    };

                    let main_tasks: Vec<Task> = all_tasks
                        .iter()
                        .filter(matches)
                        .filter(|t| self.store.show_completed_in_main || !t.completed)
                        .cloned()
                        .collect();

                    let completed_tasks: Vec<Task> = all_tasks
                        .iter()
                        .filter(matches)
                        .filter(|t| t.completed)
                        .cloned()
                        .collect();

                    if main_tasks.is_empty() {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("No tasks here. Click '+ New' to add one.")
                                    .color(pal.text_muted),
                            );
                        });
                    } else {
                        self.render_task_collection(ui, &main_tasks, &pal, true, true, &mut actions);
                    }

                    // Collapsible Completed Section with Lock / Unlock Toggle
                    if !completed_tasks.is_empty() {
                        ui.add_space(12.0);
                        Frame::none()
                            .fill(pal.surface)
                            .stroke(Stroke::new(1.0, pal.border))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let caret = if self.store.completed_section_open {
                                        ph::CARET_DOWN
                                    } else {
                                        ph::CARET_RIGHT
                                    };
                                    if ui
                                        .button(format!(
                                            "{}  Completed  {}",
                                            caret,
                                            completed_tasks.len()
                                        ))
                                        .clicked()
                                    {
                                        self.store.completed_section_open =
                                            !self.store.completed_section_open;
                                        dirty = true;
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let (lk_glyph, lk_tip) =
                                            if self.store.completed_section_locked {
                                                (
                                                    ph::LOCK,
                                                    "Locked: click to unlock and allow reverting tasks",
                                                )
                                            } else {
                                                (
                                                    ph::LOCK_OPEN,
                                                    "Unlocked: clicking checkmarks reverts tasks to TO BE DONE",
                                                )
                                            };
                                        if Self::ph_button(
                                            ui,
                                            lk_glyph,
                                            lk_tip,
                                            !self.store.completed_section_locked,
                                            &pal,
                                        )
                                        .clicked()
                                        {
                                            self.store.completed_section_locked =
                                                !self.store.completed_section_locked;
                                            dirty = true;
                                        }
                                    });
                                });
                            });

                        if self.store.completed_section_open {
                            ui.add_space(8.0);
                            let allow_revert = !self.store.completed_section_locked;
                            self.render_task_collection(
                                ui,
                                &completed_tasks,
                                &pal,
                                allow_revert,
                                false,
                                &mut actions,
                            );
                        }
                    }
                });
            });

        // Commit Drag & Drop
        if let Some(drag_id) = self.dragging_task_id {
            if ctx.input(|i| i.pointer.any_released()) {
                if let Some(target_id) = self.drag_over_task_id {
                    let tasks = &mut self.store.active_profile_mut().tasks;
                    if let Some(from) = tasks.iter().position(|t| t.id == drag_id) {
                        let moved = tasks.remove(from);
                        if let Some(mut to) = tasks.iter().position(|t| t.id == target_id) {
                            if self.drag_insert_after {
                                to += 1;
                            }
                            tasks.insert(to.min(tasks.len()), moved);
                            dirty = true;
                        } else {
                            tasks.insert(from.min(tasks.len()), moved);
                        }
                    }
                }
                self.dragging_task_id = None;
                self.drag_over_task_id = None;
            }
        }

        // Apply Task Actions
        for act in actions {
            match act {
                TaskAction::Toggle(id) => {
                    if let Some(t) = self
                        .store
                        .active_profile_mut()
                        .tasks
                        .iter_mut()
                        .find(|t| t.id == id)
                    {
                        let next = !t.completed;
                        t.set_completed(next);
                        dirty = true;
                    }
                }
                TaskAction::ToggleSubtask(tid, stid) => {
                    if let Some(t) = self
                        .store
                        .active_profile_mut()
                        .tasks
                        .iter_mut()
                        .find(|t| t.id == tid)
                    {
                        if t.toggle_subtask(stid) {
                            dirty = true;
                        }
                    }
                }
                TaskAction::Delete(id) => {
                    self.store.active_profile_mut().tasks.retain(|t| t.id != id);
                    dirty = true;
                }
                TaskAction::Edit(id) => {
                    if let Some(t) = self
                        .store
                        .active_profile()
                        .tasks
                        .iter()
                        .find(|t| t.id == id)
                        .cloned()
                    {
                        self.open_edit_task_modal(&t);
                    }
                }
            }
        }
        if dirty {
            self.persist();
        }

        self.render_task_modal(ctx, &pal);
        self.render_profile_modal(ctx, &pal);
        self.render_settings_window(ctx, &pal);
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--mcp") {
        mcp::run_mcp_server();
        return Ok(());
    }
    if args.iter().any(|a| a == "--native-messaging") {
        mcp::run_native_messaging_host();
        return Ok(());
    }
    let forced_profile = args
        .windows(2)
        .find(|w| w[0] == "--profile")
        .map(|w| w[1].clone());

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([820.0, 740.0])
            .with_min_inner_size([340.0, 480.0])
            .with_title("TODO")
            .with_icon(generate_window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "TODO",
        options,
        Box::new(move |cc| Ok(Box::new(TodoApp::new(cc, forced_profile)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_subtask_auto_complete_and_revert() {
        let mut t = Task {
            id: 1,
            title: "Parent".into(),
            description: "".into(),
            tag: "Work".into(),
            completed: false,
            created_at: Local::now().to_rfc3339(),
            deadline: None,
            completed_at: None,
            custom_band_id: None,
            urls: vec![],
            attachments: vec![],
            subtasks: vec![
                Subtask { id: 1, title: "A".into(), description: "".into(), completed: false },
                Subtask { id: 2, title: "B".into(), description: "".into(), completed: false },
            ],
            notified_before: false,
            notified_at: false,
        };
        t.toggle_subtask(1);
        assert!(!t.completed);
        t.toggle_subtask(2);
        assert!(t.completed);
        assert!(t.completed_at.is_some());
        t.toggle_subtask(1);
        assert!(!t.completed);
        assert!(t.completed_at.is_none());
    }

    #[test]
    fn test_date_format_default_dd_mmm_yyyy() {
        let parsed = DateFormatPreset::DayMonYear.parse_user_input("09-Dec-2026 14:30");
        assert!(parsed.is_some());
    }
}

