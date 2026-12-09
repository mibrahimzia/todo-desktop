use crate::models::AppStore;
use chrono::{DateTime, Duration, Local};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub download_url: String,
}

pub enum UpdateMsg {
    UpToDate,
    Available(UpdateInfo),
    Error(String),
    ReadyToInstall(PathBuf),
}

pub fn is_newer_version(remote: &str, local: &str) -> bool {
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

/// Resolve the download URL for a release payload.
///
/// Prefers an explicit top-level `download_url` (e.g. a hosted `latest.json`),
/// otherwise returns the first release asset whose URL ends in `.exe`.
pub fn select_exe_asset(val: &Value) -> Option<String> {
    if let Some(url) = val.get("download_url").and_then(|v| v.as_str()) {
        let trimmed = url.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    val.get("assets")?.as_array()?.iter().find_map(|asset| {
        asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .filter(|url| url.ends_with(".exe"))
            .map(|url| url.to_string())
    })
}

pub fn spawn_check_update(url: String) -> Receiver<UpdateMsg> {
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
                                "Release manifest missing version or TODO.exe asset.".into(),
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

pub fn spawn_download_and_stage(url: String) -> Receiver<UpdateMsg> {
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
                        "Downloaded binary too small; update aborted.".into(),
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

pub fn apply_staged_update_and_relaunch(staged_exe: &Path) -> std::io::Result<()> {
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

/// Checks deadlines across all profiles and dispatches native Windows notifications
/// before the deadline (custom minutes) and at the deadline. Returns true if flags changed.
pub fn check_and_fire_notifications(store: &mut AppStore) -> bool {
    if !store.notifications_enabled {
        return false;
    }
    let now = Local::now();
    let lead = Duration::minutes(store.notify_before_minutes.max(1));
    let mut dirty = false;

    for profile in &mut store.profiles {
        for task in &mut profile.tasks {
            if task.completed {
                continue;
            }
            let Some(dl_str) = &task.deadline else {
                continue;
            };
            let Ok(dl_dt) = DateTime::parse_from_rfc3339(dl_str) else {
                continue;
            };
            let dl_local = dl_dt.with_timezone(&Local);

            if !task.notified_at && now >= dl_local {
                let _ = notify_rust::Notification::new()
                    .summary(&format!("Deadline Reached: {}", task.title))
                    .body(&format!("Profile: {} | Tag: {}", profile.name, task.tag))
                    .show();
                task.notified_at = true;
                task.notified_before = true;
                dirty = true;
            } else if !task.notified_before && now >= (dl_local - lead) && now < dl_local {
                let _ = notify_rust::Notification::new()
                    .summary(&format!("Upcoming Deadline: {}", task.title))
                    .body(&format!(
                        "Due in {} min ({})",
                        store.notify_before_minutes, profile.name
                    ))
                    .show();
                task.notified_before = true;
                dirty = true;
            }
        }
    }
    dirty
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
}

