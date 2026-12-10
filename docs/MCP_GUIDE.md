# TODO — MCP Server Guide

`TODO.exe` includes a built-in **Model Context Protocol (MCP)** JSON-RPC 2.0 server. Changes made by any AI agent sync to the shared `%APPDATA%\TODO\data.json` store.

## Two ways to connect

### 1. In-app server (recommended — no command line)

Open **Settings → MCP Server (Local)** and tick **Run MCP server while TODO is open**. The URL is shown in the same panel:

```
http://127.0.0.1:8765/mcp
```

- Binds loopback (`127.0.0.1`) only, and sends no CORS headers, so a web page in your browser cannot read or change your tasks.
- Speaks JSON-RPC 2.0 over HTTP `POST`; notifications are acknowledged with `202 Accepted`.
- The toggle and port are saved in `data.json`, so the server comes back with the app.
- The port can only be changed while the server is stopped (1024–65535).
- The server stops when you untick the toggle or close the app.

### 2. stdio (fallback)

Unchanged, for clients that launch the executable themselves (Claude Desktop, Cursor, Windsurf). Keep this if a client only supports stdio:

```json
{
  "mcpServers": {
    "todo": {
      "command": "C:\\Path\\To\\TODO.exe",
      "args": ["--mcp"]
    }
  }
}
```

## Tools

- `create_profile` — creates a profile. Pass an optional `password` to protect it from deletion without that password.
- `switch_profile`, `list_profiles`, `list_tasks`, `add_task`, `update_task`, `toggle_task`, `delete_task`, `reorder_task`, `add_subtask`, `toggle_subtask`, `attach_file`, `manage_tags`, `add_color_band`, `export_tasks_json` — operate on the shared `%APPDATA%\TODO\data.json` store.
