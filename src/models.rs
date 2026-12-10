use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MAX_TITLE_LEN: usize = 120;
pub const MAX_DESC_LEN: usize = 1000;
pub const MAX_SUBTASK_TITLE_LEN: usize = 100;
pub const MAX_SUBTASK_DESC_LEN: usize = 300;
pub const MAX_SUBTASKS: usize = 25;
pub const MAX_URL_LEN: usize = 2048;

pub const DEFAULT_UPDATE_ENDPOINT: &str =
    "https://api.github.com/repos/mibrahimzia/todo-desktop/releases/latest";

/// Loopback port used when the in-app MCP server toggle is switched on.
pub const DEFAULT_MCP_PORT: u16 = 8765;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutMode {
    List,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DensityMode {
    Compact,
    Detailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    ObsidianCharcoal,
    FluentSlate,
    NordMist,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomThemeColors {
    pub bg: [u8; 3],
    pub surface: [u8; 3],
    pub accent: [u8; 3],
    pub highlight: [u8; 3],
    pub text: [u8; 3],
}

impl Default for CustomThemeColors {
    fn default() -> Self {
        Self {
            bg: [22, 23, 26],
            surface: [33, 35, 40],
            accent: [0, 120, 212],
            highlight: [34, 211, 238],
            text: [236, 238, 241],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateFormatPreset {
    DayMonYear, // 09-Dec-2026
    YearMonDay, // 2026-12-09
    MonDayYear, // Dec-09-2026
    DayMonthYr, // 09/12/2026
}

impl DateFormatPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::DayMonYear => "DD-MMM-YYYY (09-Dec-2026)",
            Self::YearMonDay => "YYYY-MM-DD (2026-12-09)",
            Self::MonDayYear => "MMM-DD-YYYY (Dec-09-2026)",
            Self::DayMonthYr => "DD/MM/YYYY (09/12/2026)",
        }
    }

    pub fn chrono_date_fmt(self) -> &'static str {
        match self {
            Self::DayMonYear => "%d-%b-%Y",
            Self::YearMonDay => "%Y-%m-%d",
            Self::MonDayYear => "%b-%d-%Y",
            Self::DayMonthYr => "%d/%m/%Y",
        }
    }

    pub fn chrono_datetime_fmt(self) -> &'static str {
        match self {
            Self::DayMonYear => "%d-%b-%Y %H:%M",
            Self::YearMonDay => "%Y-%m-%d %H:%M",
            Self::MonDayYear => "%b-%d-%Y %H:%M",
            Self::DayMonthYr => "%d/%m/%Y %H:%M",
        }
    }

    pub fn format_iso(self, iso: &str) -> String {
        if let Ok(dt) = DateTime::parse_from_rfc3339(iso) {
            return dt
                .with_timezone(&Local)
                .format(self.chrono_datetime_fmt())
                .to_string();
        }
        if let Ok(ndt) = NaiveDateTime::parse_from_str(iso, "%Y-%m-%d %H:%M") {
            return ndt.format(self.chrono_datetime_fmt()).to_string();
        }
        if let Ok(nd) = NaiveDate::parse_from_str(iso, "%Y-%m-%d") {
            return nd.format(self.chrono_date_fmt()).to_string();
        }
        iso.to_string()
    }

    pub fn split_iso_to_date_and_time(self, iso: &str) -> (String, u32, u32) {
        if let Ok(dt) = DateTime::parse_from_rfc3339(iso) {
            let local = dt.with_timezone(&Local);
            return (
                local.format(self.chrono_date_fmt()).to_string(),
                local.hour(),
                local.minute(),
            );
        }
        if let Ok(ndt) = NaiveDateTime::parse_from_str(iso, "%Y-%m-%d %H:%M") {
            return (
                ndt.format(self.chrono_date_fmt()).to_string(),
                ndt.hour(),
                ndt.minute(),
            );
        }
        (self.format_iso(iso), 23, 59)
    }

    pub fn parse_date_and_time(self, date_input: &str, hour: u32, minute: u32) -> Option<String> {
        let s = date_input.trim();
        if s.is_empty() {
            return None;
        }
        let d_formats = [
            self.chrono_date_fmt(),
            "%d-%b-%Y",
            "%Y-%m-%d",
            "%b-%d-%Y",
            "%d/%m/%Y",
        ];
        for fmt in d_formats {
            if let Ok(nd) = NaiveDate::parse_from_str(s, fmt) {
                let ndt = nd.and_hms_opt(hour.min(23), minute.min(59), 0)?;
                if let Some(local_dt) = Local.from_local_datetime(&ndt).single() {
                    return Some(local_dt.to_rfc3339());
                }
                return Some(ndt.format("%Y-%m-%d %H:%M").to_string());
            }
        }
        // Fallback if user typed both date and time into the date box
        self.parse_user_input(s)
    }

    pub fn parse_user_input(self, input: &str) -> Option<String> {
        let s = input.trim();
        if s.is_empty() {
            return None;
        }
        let dt_formats = [
            self.chrono_datetime_fmt(),
            "%d-%b-%Y %H:%M",
            "%Y-%m-%d %H:%M",
            "%b-%d-%Y %H:%M",
            "%d/%m/%Y %H:%M",
        ];
        for fmt in dt_formats {
            if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
                if let Some(local_dt) = Local.from_local_datetime(&ndt).single() {
                    return Some(local_dt.to_rfc3339());
                }
                return Some(ndt.format("%Y-%m-%d %H:%M").to_string());
            }
        }
        let d_formats = [
            self.chrono_date_fmt(),
            "%d-%b-%Y",
            "%Y-%m-%d",
            "%b-%d-%Y",
            "%d/%m/%Y",
        ];
        for fmt in d_formats {
            if let Ok(nd) = NaiveDate::parse_from_str(s, fmt) {
                let ndt = nd.and_hms_opt(23, 59, 0)?;
                if let Some(local_dt) = Local.from_local_datetime(&ndt).single() {
                    return Some(local_dt.to_rfc3339());
                }
                return Some(ndt.format("%Y-%m-%d %H:%M").to_string());
            }
        }
        if DateTime::parse_from_rfc3339(s).is_ok() {
            return Some(s.to_string());
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorBand {
    pub id: String,
    pub name: String,
    pub rgb: [u8; 3],
    pub is_builtin: bool,
}

impl ColorBand {
    pub fn default_bands() -> Vec<Self> {
        vec![
            Self {
                id: "todo".into(),
                name: "TO BE DONE".into(),
                rgb: [0, 120, 212],
                is_builtin: true,
            },
            Self {
                id: "todo_deadline".into(),
                name: "TO BE DONE (Deadline)".into(),
                rgb: [34, 211, 238],
                is_builtin: true,
            },
            Self {
                id: "done".into(),
                name: "DONE".into(),
                rgb: [52, 168, 83],
                is_builtin: true,
            },
            Self {
                id: "overdue".into(),
                name: "NOT DONE - DEADLINE REACHED".into(),
                rgb: [230, 126, 34],
                is_builtin: true,
            },
            Self {
                id: "urgent".into(),
                name: "URGENT".into(),
                rgb: [220, 53, 69],
                is_builtin: true,
            },
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subtask {
    pub id: u64,
    pub title: String,
    pub description: String,
    pub completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub description: String,
    pub tag: String,
    pub completed: bool,
    pub created_at: String,
    pub deadline: Option<String>,
    pub completed_at: Option<String>,
    pub custom_band_id: Option<String>,
    pub urls: Vec<String>,
    pub attachments: Vec<Attachment>,
    pub subtasks: Vec<Subtask>,
    #[serde(default)]
    pub notified_before: bool,
    #[serde(default)]
    pub notified_at: bool,
}

impl Task {
    pub fn is_overdue(&self) -> bool {
        if self.completed {
            return false;
        }
        let Some(dl) = &self.deadline else {
            return false;
        };
        if let Ok(dt) = DateTime::parse_from_rfc3339(dl) {
            return Local::now() > dt.with_timezone(&Local);
        }
        false
    }

    pub fn status_label(&self) -> &'static str {
        if self.completed {
            "DONE"
        } else if self.is_overdue() {
            "NOT DONE - DEADLINE REACHED"
        } else if self.deadline.is_some() {
            "TO BE DONE (Deadline)"
        } else {
            "TO BE DONE"
        }
    }

    pub fn effective_band<'a>(&self, bands: &'a [ColorBand]) -> &'a ColorBand {
        if let Some(cid) = &self.custom_band_id {
            if let Some(found) = bands.iter().find(|b| &b.id == cid) {
                return found;
            }
        }
        let auto_id = if self.completed {
            "done"
        } else if self.is_overdue() {
            "overdue"
        } else if self.deadline.is_some() {
            "todo_deadline"
        } else {
            "todo"
        };
        bands.iter().find(|b| b.id == auto_id).unwrap_or(&bands[0])
    }

    /// Strict two-way subtask sync:
    /// - Completing the main task marks all subtasks complete.
    /// - Unchecking the main task when all subtasks are complete automatically unchecks the last subtask.
    pub fn set_completed(&mut self, done: bool) {
        self.completed = done;
        if done {
            if self.completed_at.is_none() {
                self.completed_at = Some(Local::now().to_rfc3339());
            }
            for st in &mut self.subtasks {
                st.completed = true;
            }
        } else {
            self.completed_at = None;
            if !self.subtasks.is_empty() && self.subtasks.iter().all(|s| s.completed) {
                if let Some(last) = self.subtasks.last_mut() {
                    last.completed = false;
                }
            }
        }
    }

    pub fn toggle_subtask(&mut self, subtask_id: u64) -> bool {
        if let Some(st) = self.subtasks.iter_mut().find(|s| s.id == subtask_id) {
            st.completed = !st.completed;
            let all_done = !self.subtasks.is_empty() && self.subtasks.iter().all(|s| s.completed);
            if all_done && !self.completed {
                self.completed = true;
                self.completed_at = Some(Local::now().to_rfc3339());
            } else if !all_done && self.completed {
                self.completed = false;
                self.completed_at = None;
            }
            return true;
        }
        false
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportTaskItem {
    pub title: String,
    pub description: String,
    pub tag: String,
    pub status: String,
    pub color_band: String,
    pub created_at: String,
    pub deadline: Option<String>,
    pub completed_at: Option<String>,
    pub urls: Vec<String>,
    pub attachments: Vec<Attachment>,
    pub subtasks: Vec<Subtask>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileData {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub password: Option<String>,
    pub tasks: Vec<Task>,
    pub tags: Vec<String>,
    pub next_id: u64,
    pub bg_path: Option<String>,
    pub bg_align_x: f32,
    pub bg_align_y: f32,
    pub bg_dim: f32,
    pub bg_dim_color: [u8; 3],
}

impl ProfileData {
    pub fn new(id: String, name: String, password: Option<String>) -> Self {
        Self {
            id,
            name,
            password: password.filter(|p| !p.trim().is_empty()),
            tasks: Vec::new(),
            tags: vec![
                "Work".into(),
                "School".into(),
                "Personal".into(),
                "Priority".into(),
            ],
            next_id: 1,
            bg_path: None,
            bg_align_x: 0.5,
            bg_align_y: 0.5,
            bg_dim: 0.35,
            bg_dim_color: [16, 17, 20],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStore {
    pub profiles: Vec<ProfileData>,
    pub active_profile_id: String,
    pub show_profile_picker_on_start: bool,
    pub layout: LayoutMode,
    pub density: DensityMode,
    pub theme_mode: ThemeMode,
    pub theme_preset: ThemePreset,
    pub custom_theme: CustomThemeColors,
    pub date_format: DateFormatPreset,
    pub show_completed_in_main: bool,
    pub completed_section_open: bool,
    pub completed_section_locked: bool,
    pub color_bands: Vec<ColorBand>,
    pub notify_before_minutes: i64,
    pub notifications_enabled: bool,
    #[serde(default)]
    pub dev_update_override: Option<String>,
    #[serde(default)]
    pub mcp_server_enabled: bool,
    #[serde(default = "default_mcp_port")]
    pub mcp_server_port: u16,
}

fn default_mcp_port() -> u16 {
    DEFAULT_MCP_PORT
}

impl Default for AppStore {
    fn default() -> Self {
        let default_profile =
            ProfileData::new("default".into(), "Personal Workspace".into(), None);
        Self {
            profiles: vec![default_profile],
            active_profile_id: "default".into(),
            show_profile_picker_on_start: true,
            layout: LayoutMode::List,
            density: DensityMode::Detailed,
            theme_mode: ThemeMode::Dark,
            theme_preset: ThemePreset::ObsidianCharcoal,
            custom_theme: CustomThemeColors::default(),
            date_format: DateFormatPreset::DayMonYear,
            show_completed_in_main: false,
            completed_section_open: false,
            completed_section_locked: true,
            color_bands: ColorBand::default_bands(),
            notify_before_minutes: 15,
            notifications_enabled: true,
            dev_update_override: None,
            mcp_server_enabled: false,
            mcp_server_port: DEFAULT_MCP_PORT,
        }
    }
}

impl AppStore {
    pub fn active_profile(&self) -> &ProfileData {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    pub fn active_profile_mut(&mut self) -> &mut ProfileData {
        let idx = self
            .profiles
            .iter()
            .position(|p| p.id == self.active_profile_id)
            .unwrap_or(0);
        &mut self.profiles[idx]
    }

    pub fn update_endpoint(&self) -> String {
        self.dev_update_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(DEFAULT_UPDATE_ENDPOINT)
            .to_string()
    }
}

// Legacy v0.2 migration structs so existing data.json files never lose tasks
#[derive(Debug, Deserialize)]
struct LegacyTask {
    id: u64,
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tag: String,
    #[serde(default)]
    completed: bool,
}

// ---------------------------------------------------------------------------
// Backward compatibility: v0.2.x stored a single flat `AppData` object (no
// profiles). The migration below maps that legacy shape onto one `ProfileData`
// so user tasks, tags, theme, background and update endpoint survive the
// upgrade. `tasks`, `layout`, `density` and `theme` are required on purpose:
// a corrupt v0.3 store must never be mistaken for legacy data and overwritten.
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct LegacyAppData {
    tasks: Vec<LegacyTask>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    next_id: u64,
    layout: LayoutMode,
    density: DensityMode,
    theme: ThemeMode,
    #[serde(default)]
    show_completed_in_main: bool,
    #[serde(default)]
    completed_section_open: bool,
    #[serde(default)]
    bg_path: Option<String>,
    #[serde(default = "legacy_bg_align")]
    bg_align_x: f32,
    #[serde(default = "legacy_bg_align")]
    bg_align_y: f32,
    #[serde(default)]
    bg_dim: f32,
    #[serde(default)]
    update_manifest_url: Option<String>,
}

fn legacy_bg_align() -> f32 {
    0.5
}

fn migrate_legacy_store(content: &str) -> Option<AppStore> {
    let legacy: LegacyAppData = serde_json::from_str(content).ok()?;
    let now = Local::now().to_rfc3339();

    let next_id = legacy
        .next_id
        .max(legacy.tasks.iter().map(|t| t.id).max().unwrap_or(0) + 1);

    let tasks: Vec<Task> = legacy
        .tasks
        .into_iter()
        .map(|lt| Task {
            id: lt.id,
            title: truncate_chars(&lt.title, MAX_TITLE_LEN),
            description: truncate_chars(&lt.description, MAX_DESC_LEN),
            tag: if lt.tag.is_empty() {
                "Personal".into()
            } else {
                lt.tag
            },
            completed: lt.completed,
            created_at: now.clone(),
            deadline: None,
            completed_at: if lt.completed { Some(now.clone()) } else { None },
            custom_band_id: None,
            urls: Vec::new(),
            attachments: Vec::new(),
            subtasks: Vec::new(),
            notified_before: false,
            notified_at: false,
        })
        .collect();

    let tags = if legacy.tags.is_empty() {
        vec![
            "Work".into(),
            "School".into(),
            "Personal".into(),
            "Priority".into(),
        ]
    } else {
        legacy.tags
    };

    let profile = ProfileData {
        id: "default".into(),
        name: "Personal Workspace".into(),
        password: None,
        tasks,
        tags,
        next_id,
        bg_path: legacy.bg_path,
        bg_align_x: legacy.bg_align_x,
        bg_align_y: legacy.bg_align_y,
        bg_dim: legacy.bg_dim,
        bg_dim_color: [16, 17, 20],
    };

    Some(AppStore {
        profiles: vec![profile],
        active_profile_id: "default".into(),
        // The legacy app launched straight into the task list; keep that
        // behavior instead of surprising users with the profile picker.
        show_profile_picker_on_start: false,
        layout: legacy.layout,
        density: legacy.density,
        theme_mode: legacy.theme,
        theme_preset: ThemePreset::ObsidianCharcoal,
        custom_theme: CustomThemeColors::default(),
        date_format: DateFormatPreset::DayMonYear,
        show_completed_in_main: legacy.show_completed_in_main,
        completed_section_open: legacy.completed_section_open,
        completed_section_locked: true,
        color_bands: ColorBand::default_bands(),
        notify_before_minutes: 15,
        notifications_enabled: true,
        dev_update_override: legacy
            .update_manifest_url
            .filter(|s| !s.trim().is_empty()),
        mcp_server_enabled: false,
        mcp_server_port: DEFAULT_MCP_PORT,
    })
}

pub fn app_data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("TODO");
        let _ = std::fs::create_dir_all(&dir);
        return dir;
    }
    PathBuf::from(".")
}

pub fn attachments_dir() -> PathBuf {
    let dir = app_data_dir().join("attachments");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn data_file_path() -> PathBuf {
    let dir = app_data_dir();
    let target = dir.join("data.json");
    // v0.1.x stored data under %APPDATA%\ObsidianCheck. Copy it once before the
    // first load so those users keep their tasks.
    if !target.exists() {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let legacy = PathBuf::from(appdata)
                .join("ObsidianCheck")
                .join("data.json");
            if legacy.exists() {
                let _ = std::fs::copy(&legacy, &target);
            }
        }
    }
    target
}

pub fn load_store() -> AppStore {
    let path = data_file_path();
    if let Ok(content) = std::fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<AppStore>(&content) {
            if !parsed.profiles.is_empty() {
                return parsed;
            }
        }
        if let Some(migrated) = migrate_legacy_store(&content) {
            return migrated;
        }
    }
    AppStore::default()
}

pub fn save_store(store: &AppStore) {
    let path = data_file_path();
    if let Ok(json) = serde_json::to_string_pretty(store) {
        let _ = std::fs::write(path, json);
    }
}

pub fn build_export_json(
    tasks: &[Task],
    bands: &[ColorBand],
    fmt: DateFormatPreset,
) -> Result<String, serde_json::Error> {
    let items: Vec<ExportTaskItem> = tasks
        .iter()
        .map(|t| ExportTaskItem {
            title: t.title.clone(),
            description: t.description.clone(),
            tag: t.tag.clone(),
            status: t.status_label().to_string(),
            color_band: t.effective_band(bands).name.clone(),
            created_at: fmt.format_iso(&t.created_at),
            deadline: t.deadline.as_deref().map(|d| fmt.format_iso(d)),
            completed_at: t.completed_at.as_deref().map(|d| fmt.format_iso(d)),
            urls: t.urls.clone(),
            attachments: t.attachments.clone(),
            subtasks: t.subtasks.clone(),
        })
        .collect();
    serde_json::to_string_pretty(&items)
}

pub fn truncate_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_task() -> Task {
        Task {
            id: 1,
            title: "Ship release".into(),
            description: "Build exe and msi".into(),
            tag: "Work".into(),
            completed: false,
            created_at: "2026-01-01T00:00:00+00:00".into(),
            deadline: None,
            completed_at: None,
            custom_band_id: None,
            urls: vec![],
            attachments: vec![],
            subtasks: vec![],
            notified_before: false,
            notified_at: false,
        }
    }

    #[test]
    fn test_export_json_schema() {
        let tasks = vec![sample_task()];
        let json_str =
            build_export_json(&tasks, &ColorBand::default_bands(), DateFormatPreset::DayMonYear)
                .unwrap();
        let v: serde_json::Value = serde_json::from_str(&json_str).unwrap();
        assert_eq!(v[0]["title"], "Ship release");
        assert_eq!(v[0]["description"], "Build exe and msi");
        assert_eq!(v[0]["tag"], "Work");
    }

    #[test]
    fn test_legacy_v02_data_migrates_without_loss() {
        let legacy = r#"{
            "tasks": [
                {"id": 1, "title": "Old task", "description": "kept", "tag": "Work", "completed": true}
            ],
            "tags": ["Work", "Home"],
            "next_id": 2,
            "layout": "List",
            "density": "Detailed",
            "theme": "Dark",
            "show_completed_in_main": true,
            "completed_section_open": false,
            "bg_path": "C:\\bg.png",
            "bg_align_x": 0.25,
            "bg_align_y": 0.75,
            "bg_dim": 0.4,
            "update_manifest_url": "https://example.com/latest.json"
        }"#;

        let store = migrate_legacy_store(legacy).expect("legacy data should migrate");
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.profiles[0].tasks.len(), 1);
        assert_eq!(store.profiles[0].tasks[0].title, "Old task");
        assert!(store.profiles[0].tasks[0].completed);
        assert_eq!(store.profiles[0].next_id, 2);
        assert_eq!(store.profiles[0].tags, vec!["Work", "Home"]);
        assert_eq!(store.layout, LayoutMode::List);
        assert_eq!(store.density, DensityMode::Detailed);
        assert_eq!(store.theme_mode, ThemeMode::Dark);
        assert_eq!(store.profiles[0].bg_path.as_deref(), Some("C:\\bg.png"));
        assert_eq!(store.profiles[0].bg_align_x, 0.25);
        assert!(store.show_completed_in_main);
        assert_eq!(
            store.dev_update_override.as_deref(),
            Some("https://example.com/latest.json")
        );
    }

    #[test]
    fn test_corrupt_store_is_not_mistaken_for_legacy() {
        // A v0.3 store without the legacy `tasks`/`layout`/`density`/`theme` keys
        // must not migrate into an empty legacy profile.
        assert!(migrate_legacy_store(r#"{"profiles": [], "layout": "List"}"#).is_none());
        assert!(migrate_legacy_store("not json").is_none());
    }

    #[test]
    fn test_subtask_completion_sync_is_strict() {
        let mut task = sample_task();
        task.subtasks = vec![
            Subtask {
                id: 1,
                title: "one".into(),
                description: String::new(),
                completed: false,
            },
            Subtask {
                id: 2,
                title: "two".into(),
                description: String::new(),
                completed: false,
            },
        ];

        task.set_completed(true);
        assert!(task.completed);
        assert!(task.subtasks.iter().all(|s| s.completed));

        task.set_completed(false);
        assert!(!task.completed);
        assert!(!task.subtasks[1].completed, "last subtask must uncheck");
        assert!(task.subtasks[0].completed, "earlier subtasks stay checked");
    }
}

