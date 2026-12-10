# TODO

A minimalist Windows desktop checklist app with an Obsidian-inspired UI, custom background images, and a built-in MCP server.

## Features

- Stacked list and large-tile layouts, in compact or detailed density.
- Pointer-following drag-and-drop ordering with animated insertion gaps, persisted immediately to disk.
- Dedicated add/edit pop-up windows with title, description, tag, and icon submit.
- Subtle hover, press, dialog, and layout transitions; the supplied SVG is used for the app logo and window icon.
- Tag filtering, search, theme modes, and custom accent palettes.
- Aspect-ratio-preserving background images.
- Clean JSON export through the native save dialog.
- Built-in MCP server: on/off toggle in Settings serving loopback HTTP, plus `--mcp` over stdio for clients that launch the app.
- Native Windows deadline notifications (app-branded toasts plus an in-app banner).
- Optional per-profile passwords that gate profile deletion.
- Seamless self-updater backed by GitHub Releases.

User data lives in `%APPDATA%\TODO\data.json` and is preserved across updates.

## Build and test

```powershell
cargo check --all-targets
cargo test
cargo build --release
```

The binary is written to `target\release\TODO.exe`.

## MCP server

Turn it on in **Settings → MCP Server (Local)** and connect a client to the loopback URL it shows (`http://127.0.0.1:8765/mcp` by default) — no command line, and the toggle persists with the app.

For clients that launch the executable themselves, the stdio fallback is unchanged:

```powershell
.\target\release\TODO.exe --mcp
```

Both transports speak JSON-RPC 2.0 and support `initialize`, `tools/list`, and `tools/call` for task listing, add/update/toggle/delete, and JSON export.

## Installer

The WiX manifest in `wix\main.wxs` builds an MSI:

```powershell
cargo install cargo-wix
cargo wix
```

## Releases and CI

`.github/workflows/ci-release.yml` runs on every push and pull request against `main`:

1. Verifies `AGENTS.md` exists and no stub macros are present in `src\`.
2. Runs `cargo check --all-targets`.
3. Runs `cargo test`.
4. Builds the release binary.

Pushing a `v*` tag additionally builds the MSI, writes `latest.json`, and publishes versioned `TODO-<version>.exe`, `TODO-<version>.msi`, and `latest.json` to the GitHub Release. The app's default update endpoint points at:

```
https://api.github.com/repos/mibrahimzia/todo-desktop/releases/latest
```

Cut a release by bumping `version` in `Cargo.toml`, committing, then tagging the same version:

```powershell
# after updating version = "0.2.1" in Cargo.toml and pushing main
git tag v0.2.1
git push origin v0.2.1
```

The release job fails if the tag does not match the `Cargo.toml` version, preventing an updater loop.
To retry a release without moving its tag, manually dispatch the workflow on `main` and set `release_tag` to the existing tag (for example, `v0.2.1`). The workflow checks out that tag for the build and explicitly writes UTF-8 files without a byte-order mark.

## Contributing

`AGENTS.md` is the mandatory engineering and feature-integrity contract for this repository. Read it before changing code.
