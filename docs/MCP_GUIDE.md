# TODO — MCP Server Guide

`TODO.exe` includes a built-in **Model Context Protocol (MCP)** JSON-RPC 2.0 server over `stdio`. Changes made by any AI agent sync live to the open desktop app automatically.

## Client Configuration (Claude Desktop / Cursor / Windsurf)

```json
{
  "mcpServers": {
    "todo": {
      "command": "C:\\Path\\To\\TODO.exe",
      "args": ["--mcp"]
    }
  }
}

