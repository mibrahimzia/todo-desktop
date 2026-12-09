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
- Built-in MCP server over stdio (`--mcp`) for external agents.
- Seamless self-updater backed by GitHub Releases.

User data lives in `%APPDATA%\TODO\data.json` and is preserved across updates.

## Build and test

```powershell
cargo check --all-targets
cargo test
cargo build --release
```

The binary is written to `target\release\TODO.exe`. Release assets are renamed to the versioned form (`TODO-<version>.exe`) when packaged; see **Shipping rules** under [Installer](#installer).

## MCP server

```powershell
.\target\release\TODO.exe --mcp
```

The server speaks JSON-RPC 2.0 over stdio and supports `initialize`, `tools/list`, and `tools/call` for task listing, add/update/toggle/delete, and JSON export.

## Installer

The WiX manifest in `wix\main.wxs` builds an MSI:

```powershell
cargo install cargo-wix
cargo wix
```

### Shipping rules

These apply to every release from now on:

- **Versioned executable name.** A shipped executable must include the version in its filename — for example `TODO-0.3.1.exe`. A bare `TODO.exe` is no longer an acceptable release asset, and `latest.json`'s `download_url` / `msi_url` must follow the same name.
- **Install location.** The MSI must default to `C:\Program Files\TODO` on the `C:` drive, and the user must still be able to pick a custom directory during setup.

> v0.3.0 predates these rules: it publishes `TODO.exe` and installs per-user under `%LOCALAPPDATA%\TODO`. The next release must comply, which requires updating `ci-release.yml` and `wix\main.wxs`.

## Releases and CI

`.github/workflows/ci-release.yml` runs on every push and pull request against `main`:

1. Verifies `AGENTS.md` exists and no stub macros are present in `src\`.
2. Runs `cargo check --all-targets`.
3. Runs `cargo test`.
4. Builds the release binary.

Pushing a `v*` tag additionally builds the MSI, writes `latest.json`, and publishes the executable, `TODO.msi`, and `latest.json` to the GitHub Release (the executable is currently still named `TODO.exe`; see **Shipping rules** above). The app's default update endpoint points at:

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
