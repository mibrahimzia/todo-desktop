use crate::models::{
    build_export_json, load_store, save_store, truncate_chars, Attachment, ColorBand, ProfileData,
    Subtask, Task, MAX_DESC_LEN, MAX_SUBTASKS, MAX_SUBTASK_DESC_LEN, MAX_SUBTASK_TITLE_LEN,
    MAX_TITLE_LEN, MAX_URL_LEN,
};
use crate::updater::APP_VERSION;
use chrono::Local;
use serde_json::{json, Value};
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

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
        let Some(response) = handle_rpc_request(&req) else {
            continue;
        };
        if let Ok(out) = serde_json::to_string(&response) {
            let _ = writeln!(stdout, "{}", out);
            let _ = stdout.flush();
        }
    }
}

/// Shared JSON-RPC 2.0 dispatch for both transports. Returns `None` for
/// notifications (no `id`), which must not receive a response.
pub fn handle_rpc_request(req: &Value) -> Option<Value> {
    let req_id = req.get("id").cloned()?;
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let result = handle_mcp_method(method, req.get("params").cloned().unwrap_or(json!({})));
    Some(json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "result": result
    }))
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

const MAX_HTTP_HEAD: usize = 32 * 1024;
const MAX_HTTP_BODY: usize = 4 * 1024 * 1024;

/// In-process MCP server bound to loopback, owned by the Settings toggle.
///
/// Clients that cannot be told to launch `TODO.exe --mcp` (stdio) add the
/// `http://127.0.0.1:<port>/mcp` URL instead. Loopback only and no CORS
/// headers, so a page in the user's browser cannot read or mutate tasks.
pub struct HttpMcpServer {
    port: u16,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl HttpMcpServer {
    pub fn start(port: u16) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let bound_port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = std::thread::spawn(move || {
            while !worker_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = serve_http_connection(stream);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(40));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            port: bound_port,
            stop,
            worker: Some(worker),
        })
    }

    #[cfg(test)]
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.port)
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for HttpMcpServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn serve_http_connection(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];

    let head_end = loop {
        if let Some(pos) = find_bytes(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_HTTP_HEAD {
            return write_text(&mut stream, 431, "Request header too large.");
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
    };

    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let header = |name: &str| {
        headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };

    let content_length = header("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    if content_length > MAX_HTTP_BODY {
        return write_text(&mut stream, 413, "Request body too large.");
    }

    let mut body = buf[head_end..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);

    match method.as_str() {
        "POST" => {
            if path != "/mcp" && path != "/" {
                return write_text(&mut stream, 404, "POST JSON-RPC to /mcp.");
            }
            // A browser page on another origin must not be able to drive the
            // task list: require a loopback Origin (when one is sent) and a JSON
            // content type, which a cross-site form/fetch cannot satisfy
            // without a CORS preflight we never approve.
            if let Some(origin) = header("origin") {
                if !is_loopback_origin(origin) {
                    return write_text(&mut stream, 403, "Cross-origin requests are not allowed.");
                }
            }
            if let Some(content_type) = header("content-type") {
                if !content_type
                    .to_ascii_lowercase()
                    .starts_with("application/json")
                {
                    return write_text(&mut stream, 415, "Content-Type must be application/json.");
                }
            }
            let Ok(request) = serde_json::from_slice::<Value>(&body) else {
                return write_json(
                    &mut stream,
                    400,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": Value::Null,
                        "error": { "code": -32700, "message": "Parse error" }
                    }),
                );
            };
            match handle_rpc_request(&request) {
                Some(response) => write_json(&mut stream, 200, &response),
                // Notifications carry no id and get an empty 202.
                None => write_response(&mut stream, 202, "text/plain; charset=utf-8", b""),
            }
        }
        "GET" | "HEAD" => write_text(
            &mut stream,
            405,
            "This MCP endpoint accepts JSON-RPC 2.0 POSTs on /mcp.",
        ),
        // Some clients close a session with DELETE; treat it as a no-op.
        "DELETE" => write_response(&mut stream, 202, "text/plain; charset=utf-8", b""),
        _ => write_response(&mut stream, 405, "text/plain; charset=utf-8", b""),
    }
}

/// True for origins that name this machine's loopback interface, e.g.
/// `http://127.0.0.1:8765` or `http://localhost`. Anything else (including
/// `null`) is a foreign page and must not reach the task store.
fn is_loopback_origin(origin: &str) -> bool {
    let rest = origin.trim().to_ascii_lowercase();
    let rest = match rest.split_once("://") {
        Some((scheme, rest)) if scheme == "http" || scheme == "https" => rest,
        _ => return false,
    };
    let authority = rest.split('/').next().unwrap_or_default();
    // Strip the port, taking care of bracketed IPv6 authorities.
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => authority,
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn write_json(stream: &mut TcpStream, status: u16, value: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    write_response(stream, status, "application/json", &body)
}

fn write_text(stream: &mut TcpStream, status: u16, text: &str) -> std::io::Result<()> {
    write_response(stream, status, "text/plain; charset=utf-8", text.as_bytes())
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status,
        status_reason(status),
        content_type,
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

fn status_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        _ => "OK",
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
                    "description": "Create a new checklist profile for a clean canvas, optionally protected by a password.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string" },
                            "password": { "type": "string", "description": "Optional password required to delete this profile." }
                        },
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
            let password = args
                .get("password")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let id = format!("profile_{}", Local::now().timestamp_millis());
            store
                .profiles
                .push(ProfileData::new(id.clone(), name.clone(), password));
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

    fn http_post_with(port: u16, headers: &[(&str, &str)], body: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback");
        let mut request = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        for (name, value) in headers {
            request.push_str(&format!("{}: {}\r\n", name, value));
        }
        request.push_str("\r\n");
        request.push_str(body);
        stream.write_all(request.as_bytes()).expect("write request");
        let mut response = String::new();
        stream.read_to_string(&mut response).expect("read response");
        response
    }

    fn http_post(port: u16, body: &str) -> String {
        http_post_with(port, &[("Content-Type", "application/json")], body)
    }

    #[test]
    fn test_http_transport_initialize_and_notification() {
        // Port 0 asks the OS for a free loopback port.
        let server = HttpMcpServer::start(0).expect("bind loopback");
        let port = server.port();
        assert!(port > 0);

        let response = http_post(
            port,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        );
        assert!(response.starts_with("HTTP/1.1 200 OK"), "got: {}", response);
        let body = response
            .split("\r\n\r\n")
            .nth(1)
            .unwrap_or_default()
            .to_string();
        let value: Value = serde_json::from_str(&body).expect("json-rpc body");
        assert_eq!(value["id"], 1);
        assert_eq!(value["result"]["serverInfo"]["name"], "todo-mcp");

        // A notification (no id) must be acknowledged without a body.
        let ack = http_post(port, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        assert!(ack.starts_with("HTTP/1.1 202 Accepted"), "got: {}", ack);
    }

    #[test]
    fn test_http_transport_rejects_foreign_origin_and_form_posts() {
        let server = HttpMcpServer::start(0).expect("bind loopback");
        let port = server.port();
        let body = r#"{"jsonrpc":"2.0","id":7,"method":"initialize","params":{}}"#;

        // A page on any other origin must not drive the task store.
        let cross_site = http_post_with(
            port,
            &[("Content-Type", "application/json"), ("Origin", "https://evil.example")],
            body,
        );
        assert!(
            cross_site.starts_with("HTTP/1.1 403 Forbidden"),
            "got: {}",
            cross_site
        );

        // Plain form content types bypass preflight, so they are refused.
        let form = http_post_with(port, &[("Content-Type", "text/plain")], body);
        assert!(
            form.starts_with("HTTP/1.1 415 Unsupported Media Type"),
            "got: {}",
            form
        );

        // Loopback origins and header-less local clients still work.
        let local = http_post_with(
            port,
            &[
                ("Content-Type", "application/json"),
                ("Origin", "http://localhost:3000"),
            ],
            body,
        );
        assert!(local.starts_with("HTTP/1.1 200 OK"), "got: {}", local);
    }
}

