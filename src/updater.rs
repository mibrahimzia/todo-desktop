use crate::models::{app_data_dir, AppStore};
use crate::theme::EMBEDDED_LOGO_PNG;
use chrono::{DateTime, Local};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const WINDOWS_AUMID: &str = "com.mibrahimzia.todo";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub download_url: String,
}

#[derive(Debug, Clone)]
pub enum UpdateMsg {
    UpToDate,
    Available(UpdateInfo),
    ReadyToInstall(PathBuf),
    Error(String),
}

/// Registers HKCU AppUserModelId with DisplayName="TODO" and embedded logo.png so
/// Windows Action Center displays TODO instead of Windows PowerShell (even for portable exe).
pub fn ensure_windows_aumid_registered() {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let icon_path = app_data_dir().join("logo.png");
        if !icon_path.exists() {
            let _ = std::fs::write(&icon_path, EMBEDDED_LOGO_PNG);
        }
        let reg_key = format!(r"HKCU\Software\Classes\AppUserModelId\{}", WINDOWS_AUMID);
        let _ = std::process::Command::new("reg")
            .args(["add", &reg_key, "/v", "DisplayName", "/t", "REG_SZ", "/d", "TODO", "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Some(icon_str) = icon_path.to_str() {
            let _ = std::process::Command::new("reg")
                .args(["add", &reg_key, "/v", "IconUri", "/t", "REG_SZ", "/d", icon_str, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
    }
}

pub fn send_native_notification(title: &str, body: &str) {
    #[cfg(target_os = "windows")]
    {
        use winrt_notification::{Duration as ToastDuration, Sound, Toast};
        let _ = Toast::new(WINDOWS_AUMID)
            .title(title)
            .text1(body)
            .sound(Some(Sound::Default))
            .duration(ToastDuration::Short)
            .show();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (title, body);
    }
}

/// Checks deadlines across all profiles, fires native WinRT toasts, and returns
/// triggered `(title, body)` alerts for the in-app banner.
pub fn check_and_fire_notifications(store: &mut AppStore) -> (bool, Vec<(String, String)>) {
    if !store.notifications_enabled {
        return (false, Vec::new());
    }
    let now = Local::now();
    let lead = chrono::Duration::minutes(store.notify_before_minutes.max(1));
    let mut changed = false;
    let mut alerts: Vec<(String, String)> = Vec::new();

    for prof in &mut store.profiles {
        for task in &mut prof.tasks {
            if task.completed {
                continue;
            }
            let Some(dl_str) = &task.deadline else {
                continue;
            };
            let Ok(parsed) = DateTime::parse_from_rfc3339(dl_str) else {
                continue;
            };
            let dl_local = parsed.with_timezone(&Local);
            let remaining = dl_local.signed_duration_since(now);

            if remaining <= chrono::Duration::zero() && !task.notified_at {
                let title = "TODO — Deadline Reached".to_string();
                let body = format!("{} ({})", task.title, prof.name);
                send_native_notification(&title, &body);
                alerts.push((title, body));
                task.notified_at = true;
                task.notified_before = true;
                changed = true;
            } else if remaining > chrono::Duration::zero()
                && remaining <= lead
                && !task.notified_before
            {
                let mins = remaining.num_minutes().max(1);
                let title = format!("TODO — Due in {} min", mins);
                let body = format!("{} ({})", task.title, prof.name);
                send_native_notification(&title, &body);
                alerts.push((title, body));
                task.notified_before = true;
                changed = true;
            }
        }
    }
    (changed, alerts)
}

fn parse_semver(s: &str) -> (u32, u32, u32) {
    let clean = s.trim().trim_start_matches('v');
    let mut parts = clean.split('.');
    let major = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}

fn is_newer_version(candidate: &str, current: &str) -> bool {
    parse_semver(candidate) > parse_semver(current)
}

/// Picks the Windows executable to download: an explicit top-level
/// `download_url` (our `latest.json`) wins; otherwise the first release asset
/// whose URL ends in `.exe`, so versioned names like `TODO-0.3.1.exe` work.
fn select_exe_asset(json: &Value) -> Option<String> {
    if let Some(url) = json.get("download_url").and_then(|v| v.as_str()) {
        if !url.trim().is_empty() {
            return Some(url.to_string());
        }
    }
    json.get("assets")
        .and_then(|a| a.as_array())
        .and_then(|assets| {
            assets.iter().find_map(|asset| {
                let url = asset.get("browser_download_url")?.as_str()?;
                let path = url.split('?').next().unwrap_or("");
                if path.to_ascii_lowercase().ends_with(".exe") {
                    Some(url.to_string())
                } else {
                    None
                }
            })
        })
}

pub fn spawn_check_update(endpoint: String) -> Receiver<UpdateMsg> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let resp = ureq::get(&endpoint)
            .set("User-Agent", "TODO-Desktop-Updater")
            .call();
        match resp {
            Ok(r) => match r.into_json::<Value>() {
                Ok(json) => {
                    let tag = json
                        .get("tag_name")
                        .or_else(|| json.get("version"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if !is_newer_version(tag, APP_VERSION) {
                        let _ = tx.send(UpdateMsg::UpToDate);
                        return;
                    }
                    if let Some(url) = select_exe_asset(&json) {
                        let _ = tx.send(UpdateMsg::Available(UpdateInfo {
                            version: tag.trim_start_matches('v').to_string(),
                            download_url: url,
                        }));
                    } else {
                        let _ = tx.send(UpdateMsg::Error(
                            "Release found, but no .exe asset is attached.".into(),
                        ));
                    }
                }
                Err(e) => {
                    let _ = tx.send(UpdateMsg::Error(format!("Invalid release metadata: {}", e)));
                }
            },
            Err(e) => {
                let _ = tx.send(UpdateMsg::Error(format!("Update check failed: {}", e)));
            }
        }
    });
    rx
}

pub fn spawn_download_and_stage(download_url: String) -> Receiver<UpdateMsg> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let resp = ureq::get(&download_url)
            .set("User-Agent", "TODO-Desktop-Updater")
            .call();
        match resp {
            Ok(r) => {
                let mut reader = r.into_reader();
                let staged = std::env::temp_dir().join("TODO_update.exe");
                match std::fs::File::create(&staged) {
                    Ok(mut f) => match std::io::copy(&mut reader, &mut f) {
                        Ok(_) => {
                            let _ = tx.send(UpdateMsg::ReadyToInstall(staged));
                        }
                        Err(e) => {
                            let _ = tx.send(UpdateMsg::Error(format!("Download error: {}", e)));
                        }
                    },
                    Err(e) => {
                        let _ = tx.send(UpdateMsg::Error(format!("Could not stage file: {}", e)));
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(UpdateMsg::Error(format!("Download failed: {}", e)));
            }
        }
    });
    rx
}

pub fn apply_staged_update_and_relaunch(staged_exe: &PathBuf) -> std::io::Result<()> {
    let current_exe = std::env::current_exe()?;
    let script_path = std::env::temp_dir().join("todo_apply_update.bat");
    let script = format!(
        "@echo off\r\n\
         timeout /t 2 /nobreak > nul\r\n\
         move /Y \"{}\" \"{}\"\r\n\
         start \"\" \"{}\"\r\n\
         del \"%~f0\"\r\n",
        staged_exe.display(),
        current_exe.display(),
        current_exe.display()
    );
    std::fs::write(&script_path, script)?;
    std::process::Command::new("cmd")
        .args(["/C", &script_path.to_string_lossy()])
        .spawn()?;
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_version_compare() {
        assert!(is_newer_version("0.3.1", "0.3.0"));
        assert!(is_newer_version("v1.0.0", "0.9.9"));
        assert!(!is_newer_version("0.3.1", "0.3.1"));
        assert!(!is_newer_version("0.1.9", "0.2.0"));
    }

    #[test]
    fn test_select_exe_asset() {
        // An explicit top-level download_url wins (e.g. a hosted latest.json).
        let explicit = json!({
            "download_url": "https://example.com/TODO-0.3.1.exe",
            "assets": [{"browser_download_url": "https://example.com/other.exe"}]
        });
        assert_eq!(
            select_exe_asset(&explicit).as_deref(),
            Some("https://example.com/TODO-0.3.1.exe")
        );

        // Otherwise fall back to the first asset ending in .exe, skipping others.
        let assets = json!({
            "assets": [
                {"browser_download_url": "https://example.com/TODO-0.3.1.msi"},
                {"browser_download_url": "https://example.com/TODO-0.3.1.exe"},
                {"browser_download_url": "https://example.com/setup.exe"}
            ]
        });
        assert_eq!(
            select_exe_asset(&assets).as_deref(),
            Some("https://example.com/TODO-0.3.1.exe")
        );

        // No usable URL yields None.
        assert_eq!(select_exe_asset(&json!({"assets": []})), None);
        assert_eq!(select_exe_asset(&json!({})), None);
    }
}

