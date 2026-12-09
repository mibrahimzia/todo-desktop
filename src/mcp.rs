use crate::models::{
    build_export_json, load_store, save_store, truncate_chars, Attachment, ColorBand, ProfileData,
    Subtask, Task, MAX_DESC_LEN, MAX_SUBTASKS, MAX_SUBTASK_DESC_LEN, MAX_SUBTASK_TITLE_LEN,
    MAX_TITLE_LEN, MAX_URL_LEN,
};
use crate::updater::APP_VERSION;
use chrono::Local;
use serde_json::{json, Value};
use std::io::{BufRead, Read, Write};

pub fn run_mcp_server() {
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
        let Some(req_id) = req.get("id").cloned() else {
            continue;
        };
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let result = handle_mcp_method(method, req.get("params").cloned().unwrap_or(json!({})));

        let response = json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": result
        });
        if let Ok(out) = serde_json::to_string(&response) {
            let _ = writeln!(stdout, "{}", out);
            let _ = stdout.flush();
        }
    }
}

/// Chrome Native Messaging bridge (`TODO.exe --native-messaging`) for live Phase 2 extension sync
pub fn run_native_messaging_host() {
    let mut stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    loop {
        let mut len_buf = [0u8; 4];
        if stdin.read_exact(&mut len_buf).is_err() {
            break;
        }
        let msg_len = u32::from_le_bytes(len_buf) as usize;
        if msg_len == 0 || msg_len > 10 * 1024 * 1024 {
            break;
        }
        let mut payload = vec![0u8; msg_len];
        if stdin.read_exact(&mut payload).is_err() {
            break;
        }
        let resp = match serde_json::from_slice::<Value>(&payload) {
            Ok(req) => {
                let action = req.get("action").and_then(|a| a.as_str()).unwrap_or("");
                match action {
                    "get_store" => json!({ "ok": true, "store": load_store() }),
                    "call_tool" => {
                        let name = req.get("name").and_then(|n| n.as_str()).unwrap_or("");
                        let args = req.get("arguments").cloned().unwrap_or(json!({}));
                        let res = execute_tool(name, args);
                        json!({ "ok": true, "result": res })
                    }
                    _ => json!({ "ok": false, "error": "Unknown native action" }),
                }
            }
            Err(e) => json!({ "ok": false, "error": format!("Invalid JSON: {}", e) }),
        };
        if let Ok(out_bytes) = serde_json::to_vec(&resp) {
            let out_len = (out_bytes.len() as u32).to_le_bytes();
            if stdout.write_all(&out_len).is_err() || stdout.write_all(&out_bytes).is_err() {
                break;
            }
            let _ = stdout.flush();
        }
    }
}

pub fn handle_mcp_method(method: &str, params: Value) -> Value {
    match method {
        "initialize" => json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "todo-mcp", "version": APP_VERSION }
        }),
        "tools/list" => json!({
            "tools": [
                {
                    "name": "list_profiles",
                    "description": "List all checklist profiles/windows and the active profile id.",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "create_profile",
                    "description": "Create a new checklist profile for a clean canvas.",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "name": { "type": "string" } },
                        "required": ["name"]
                    }
                },
                {
                    "name": "switch_profile",
                    "description": "Switch the active profile by profile_id.",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "profile_id": { "type": "string" } },
                        "required": ["profile_id"]
                    }
                },
                {
                    "name": "list_tasks",
                    "description": "List tasks in the active (or specified) profile with optional tag filter.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "profile_id": { "type": "string" },
                            "tag": { "type": "string" }
                        }
                    }
                },
                {
                    "name": "add_task",
                    "description": "Create a task with title (max 120), description (max 1000), tag, optional deadline, color_band_id, urls, and attachments.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "profile_id": { "type": "string" },
                            "title": { "type": "string" },
                            "description": { "type": "string" },
                            "tag": { "type": "string" },
                            "deadline": { "type": "string", "description": "Date/time string e.g. 09-Dec-2026 18:00 or ISO-8601" },
                            "color_band_id": { "type": "string" },
                            "urls": { "type": "array", "items": { "type": "string" } }
                        },
                        "required": ["title"]
                    }
                },
                {
                    "name": "update_task",
                    "description": "Update task fields. completed_at can ONLY be edited when the task is already marked completed.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "profile_id": { "type": "string" },
                            "id": { "type": "integer" },
                            "title": { "type": "string" },
                            "description": { "type": "string" },
                            "tag": { "type": "string" },
                            "deadline": { "type": "string" },
                            "completed_at": { "type": "string" },
                            "color_band_id": { "type": "string" },
                            "urls": { "type": "array", "items": { "type": "string" } }
                        },
                        "required": ["id"]
                    }
                },
                {
                    "name": "toggle_task",
                    "description": "Toggle task completion (marking done completes all subtasks; reverting respects lock unless force=true).",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "profile_id": { "type": "string" },
                            "id": { "type": "integer" }
                        },
                        "required": ["id"]
                    }
                },
                {
                    "name": "delete_task",
                    "description": "Delete a task by id.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "profile_id": { "type": "string" },
                            "id": { "type": "integer" }
                        },
                        "required": ["id"]
                    }
                },
                {
                    "name": "reorder_task",
                    "description": "Move a task to a new zero-based index in the profile.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "profile_id": { "type": "string" },
                            "id": { "type": "integer" },
                            "new_index": { "type": "integer" }
                        },
                        "required": ["id", "new_index"]
                    }
                },
                {
                    "name": "add_subtask",
                    "description": "Add a subtask to a task (strictly capped at 25 subtasks per task).",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "profile_id": { "type": "string" },
                            "task_id": { "type": "integer" },
                            "title": { "type": "string" },
                            "description": { "type": "string" }
                        },
                        "required": ["task_id", "title"]
                    }
                },
                {
                    "name": "toggle_subtask",
                    "description": "Toggle a subtask; completing all subtasks auto-completes parent, unchecking one reverts parent.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "profile_id": { "type": "string" },
                            "task_id": { "type": "integer" },
                            "subtask_id": { "type": "integer" }
                        },
                        "required": ["task_id", "subtask_id"]
                    }
                },
                {
                    "name": "attach_file",
                    "description": "Attach a local file path to a task.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "profile_id": { "type": "string" },
                            "task_id": { "type": "integer" },
                            "name": { "type": "string" },
                            "path": { "type": "string" }
                        },
                        "required": ["task_id", "path"]
                    }
                },
                {
                    "name": "manage_tags",
                    "description": "Add or remove a tag in the profile.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "profile_id": { "type": "string" },
                            "action": { "type": "string", "enum": ["add", "remove"] },
                            "tag": { "type": "string" }
                        },
                        "required": ["action", "tag"]
                    }
                },
                {
                    "name": "add_color_band",
                    "description": "Add a custom color band (e.g. VERY VERY URGENT) with RGB values.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string" },
                            "r": { "type": "integer" },
                            "g": { "type": "integer" },
                            "b": { "type": "integer" }
                        },
                        "required": ["name", "r", "g", "b"]
                    }
                },
                {
                    "name": "export_tasks_json",
                    "description": "Export tasks with status, color_band, created_at, deadline, completed_at, urls, attachments, and subtasks.",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "profile_id": { "type": "string" } }
                    }
                }
            ]
        }),
        "tools/call" => {
            let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let out = execute_tool(name, args);
            json!({ "content": [{ "type": "text", "text": out }] })
        }
        _ => json!({}),
    }
}

pub fn execute_tool(tool_name: &str, args: Value) -> String {
    let mut store = load_store();
    let date_fmt = store.date_format;

    let target_profile_idx = |s: &crate::models::AppStore, a: &Value| -> usize {
        if let Some(pid) = a.get("profile_id").and_then(|v| v.as_str()) {
            if let Some(i) = s.profiles.iter().position(|p| p.id == pid) {
                return i;
            }
        }
        s.profiles
            .iter()
            .position(|p| p.id == s.active_profile_id)
            .unwrap_or(0)
    };

    match tool_name {
        "list_profiles" => {
            let list: Vec<Value> = store
                .profiles
                .iter()
                .map(|p| json!({ "id": p.id, "name": p.name, "task_count": p.tasks.len() }))
                .collect();
            json!({ "active_profile_id": store.active_profile_id, "profiles": list }).to_string()
        }
        "create_profile" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                return "Error: profile name cannot be empty".into();
            }
            let id = format!("profile_{}", Local::now().timestamp_millis());
            store.profiles.push(ProfileData::new(id.clone(), name.clone()));
            save_store(&store);
            json!({ "id": id, "name": name }).to_string()
        }
        "switch_profile" => {
            let pid = args.get("profile_id").and_then(|v| v.as_str()).unwrap_or("");
            if store.profiles.iter().any(|p| p.id == pid) {
                store.active_profile_id = pid.to_string();
                save_store(&store);
                format!("Switched active profile to {}", pid)
            } else {
                format!("Error: profile '{}' not found", pid)
            }
        }
        "list_tasks" => {
            let idx = target_profile_idx(&store, &args);
            let tag = args.get("tag").and_then(|v| v.as_str());
            let tasks: Vec<&Task> = store.profiles[idx]
                .tasks
                .iter()
                .filter(|t| tag.map_or(true, |tf| t.tag == tf))
                .collect();
            serde_json::to_string_pretty(&tasks).unwrap_or_default()
        }
        "add_task" => {
            let idx = target_profile_idx(&store, &args);
            let raw_title = args.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
            if raw_title.is_empty() {
                return "Error: title cannot be empty".into();
            }
            let title = truncate_chars(raw_title, MAX_TITLE_LEN);
            let desc = truncate_chars(
                args.get("description").and_then(|v| v.as_str()).unwrap_or("").trim(),
                MAX_DESC_LEN,
            );
            let prof = &mut store.profiles[idx];
            let tag = args
                .get("tag")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| prof.tags.first().cloned().unwrap_or_else(|| "Personal".into()));
            if !prof.tags.contains(&tag) {
                prof.tags.push(tag.clone());
            }
            let deadline = args
                .get("deadline")
                .and_then(|v| v.as_str())
                .and_then(|d| date_fmt.parse_user_input(d));
            let urls: Vec<String> = args
                .get("urls")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|u| u.as_str())
                        .map(|s| truncate_chars(s.trim(), MAX_URL_LEN))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let custom_band_id = args
                .get("color_band_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let task = Task {
                id: prof.next_id,
                title,
                description: desc,
                tag,
                completed: false,
                created_at: Local::now().to_rfc3339(),
                deadline,
                completed_at: None,
                custom_band_id,
                urls,
                attachments: Vec::new(),
                subtasks: Vec::new(),
                notified_before: false,
                notified_at: false,
            };
            prof.next_id += 1;
            prof.tasks.insert(0, task.clone());
            save_store(&store);
            serde_json::to_string_pretty(&task).unwrap_or_default()
        }
        "update_task" => {
            let idx = target_profile_idx(&store, &args);
            let id = args.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            let prof = &mut store.profiles[idx];
            let Some(task) = prof.tasks.iter_mut().find(|t| t.id == id) else {
                return format!("Error: task id {} not found", id);
            };
            if let Some(t) = args.get("title").and_then(|v| v.as_str()) {
                if !t.trim().is_empty() {
                    task.title = truncate_chars(t.trim(), MAX_TITLE_LEN);
                }
            }
            if let Some(d) = args.get("description").and_then(|v| v.as_str()) {
                task.description = truncate_chars(d.trim(), MAX_DESC_LEN);
            }
            if let Some(tag) = args.get("tag").and_then(|v| v.as_str()) {
                let clean = tag.trim().to_string();
                if !clean.is_empty() {
                    task.tag = clean.clone();
                    if !prof.tags.contains(&clean) {
                        prof.tags.push(clean);
                    }
                }
            }
            if let Some(dl) = args.get("deadline").and_then(|v| v.as_str()) {
                task.deadline = date_fmt.parse_user_input(dl);
                task.notified_before = false;
                task.notified_at = false;
            }
            if let Some(ca) = args.get("completed_at").and_then(|v| v.as_str()) {
                if !task.completed {
                    return "Error: completed_at cannot be edited before the task is marked completed.".into();
                }
                if let Some(parsed) = date_fmt.parse_user_input(ca) {
                    task.completed_at = Some(parsed);
                }
            }
            if let Some(band) = args.get("color_band_id").and_then(|v| v.as_str()) {
                task.custom_band_id = if band.is_empty() { None } else { Some(band.to_string()) };
            }
            if let Some(arr) = args.get("urls").and_then(|v| v.as_array()) {
                task.urls = arr
                    .iter()
                    .filter_map(|u| u.as_str())
                    .map(|s| truncate_chars(s.trim(), MAX_URL_LEN))
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            let out = serde_json::to_string_pretty(&task).unwrap_or_default();
            save_store(&store);
            out
        }
        "toggle_task" => {
            let idx = target_profile_idx(&store, &args);
            let id = args.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            if let Some(task) = store.profiles[idx].tasks.iter_mut().find(|t| t.id == id) {
                let next = !task.completed;
                task.set_completed(next);
                let out = serde_json::to_string_pretty(&task).unwrap_or_default();
                save_store(&store);
                out
            } else {
                format!("Error: task id {} not found", id)
            }
        }
        "delete_task" => {
            let idx = target_profile_idx(&store, &args);
            let id = args.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            let before = store.profiles[idx].tasks.len();
            store.profiles[idx].tasks.retain(|t| t.id != id);
            if store.profiles[idx].tasks.len() < before {
                save_store(&store);
                format!("Deleted task {}", id)
            } else {
                format!("Error: task id {} not found", id)
            }
        }
        "reorder_task" => {
            let idx = target_profile_idx(&store, &args);
            let id = args.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            let new_idx = args.get("new_index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let tasks = &mut store.profiles[idx].tasks;
            if let Some(pos) = tasks.iter().position(|t| t.id == id) {
                let item = tasks.remove(pos);
                let bounded = new_idx.min(tasks.len());
                tasks.insert(bounded, item);
                save_store(&store);
                format!("Moved task {} to index {}", id, bounded)
            } else {
                format!("Error: task id {} not found", id)
            }
        }
        "add_subtask" => {
            let idx = target_profile_idx(&store, &args);
            let task_id = args.get("task_id").and_then(|v| v.as_u64()).unwrap_or(0);
            let raw_title = args.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
            if raw_title.is_empty() {
                return "Error: subtask title cannot be empty".into();
            }
            let Some(task) = store.profiles[idx].tasks.iter_mut().find(|t| t.id == task_id) else {
                return format!("Error: task id {} not found", task_id);
            };
            if task.subtasks.len() >= MAX_SUBTASKS {
                return format!(
                    "Error: subtask limit reached ({}/{} max per task).",
                    MAX_SUBTASKS, MAX_SUBTASKS
                );
            }
            let next_st_id = task.subtasks.iter().map(|s| s.id).max().unwrap_or(0) + 1;
            let st = Subtask {
                id: next_st_id,
                title: truncate_chars(raw_title, MAX_SUBTASK_TITLE_LEN),
                description: truncate_chars(
                    args.get("description").and_then(|v| v.as_str()).unwrap_or("").trim(),
                    MAX_SUBTASK_DESC_LEN,
                ),
                completed: false,
            };
            task.subtasks.push(st.clone());
            if task.completed {
                task.completed = false;
                task.completed_at = None;
            }
            save_store(&store);
            serde_json::to_string_pretty(&st).unwrap_or_default()
        }
        "toggle_subtask" => {
            let idx = target_profile_idx(&store, &args);
            let task_id = args.get("task_id").and_then(|v| v.as_u64()).unwrap_or(0);
            let st_id = args.get("subtask_id").and_then(|v| v.as_u64()).unwrap_or(0);
            if let Some(task) = store.profiles[idx].tasks.iter_mut().find(|t| t.id == task_id) {
                if task.toggle_subtask(st_id) {
                    let out = serde_json::to_string_pretty(&task).unwrap_or_default();
                    save_store(&store);
                    out
                } else {
                    format!("Error: subtask id {} not found", st_id)
                }
            } else {
                format!("Error: task id {} not found", task_id)
            }
        }
        "attach_file" => {
            let idx = target_profile_idx(&store, &args);
            let task_id = args.get("task_id").and_then(|v| v.as_u64()).unwrap_or(0);
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            if path.is_empty() {
                return "Error: path cannot be empty".into();
            }
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| {
                    std::path::Path::new(path)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "attachment".into())
                });
            if let Some(task) = store.profiles[idx].tasks.iter_mut().find(|t| t.id == task_id) {
                task.attachments.push(Attachment {
                    name,
                    path: path.to_string(),
                });
                save_store(&store);
                "Attachment added".into()
            } else {
                format!("Error: task id {} not found", task_id)
            }
        }
        "manage_tags" => {
            let idx = target_profile_idx(&store, &args);
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let tag = args.get("tag").and_then(|v| v.as_str()).unwrap_or("").trim();
            if tag.is_empty() {
                return "Error: tag cannot be empty".into();
            }
            let prof = &mut store.profiles[idx];
            match action {
                "add" => {
                    if !prof.tags.contains(&tag.to_string()) {
                        prof.tags.push(tag.to_string());
                        save_store(&store);
                    }
                    format!("Tag '{}' ready", tag)
                }
                "remove" => {
                    if prof.tags.len() <= 1 {
                        return "Error: cannot remove the last remaining tag".into();
                    }
                    prof.tags.retain(|t| t != tag);
                    save_store(&store);
                    format!("Removed tag '{}'", tag)
                }
                _ => "Error: action must be 'add' or 'remove'".into(),
            }
        }
        "add_color_band" => {
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
            if name.is_empty() {
                return "Error: band name cannot be empty".into();
            }
            let r = args.get("r").and_then(|v| v.as_u64()).unwrap_or(0).min(255) as u8;
            let g = args.get("g").and_then(|v| v.as_u64()).unwrap_or(120).min(255) as u8;
            let b = args.get("b").and_then(|v| v.as_u64()).unwrap_or(212).min(255) as u8;
            let id = format!("custom_{}", Local::now().timestamp_millis());
            let band = ColorBand {
                id: id.clone(),
                name: name.to_string(),
                rgb: [r, g, b],
                is_builtin: false,
            };
            store.color_bands.push(band.clone());
            save_store(&store);
            serde_json::to_string_pretty(&band).unwrap_or_default()
        }
        "export_tasks_json" => {
            let idx = target_profile_idx(&store, &args);
            build_export_json(&store.profiles[idx].tasks, &store.color_bands, store.date_format)
                .unwrap_or_default()
        }
        _ => format!("Unknown tool: {}", tool_name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_initialize_and_tool_list() {
        let init = handle_mcp_method("initialize", json!({}));
        assert_eq!(init["protocolVersion"], "2024-11-05");
        assert_eq!(init["serverInfo"]["name"], "todo-mcp");

        let list = handle_mcp_method("tools/list", json!({}));
        let names: Vec<&str> = list["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        for expected in [
            "list_profiles",
            "list_tasks",
            "add_task",
            "update_task",
            "toggle_task",
            "delete_task",
            "add_subtask",
            "toggle_subtask",
            "export_tasks_json",
        ] {
            assert!(names.contains(&expected), "missing tool: {}", expected);
        }
    }
}

