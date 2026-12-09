# AGENTS.md â€” Mandatory Engineering & Feature Integrity Contract

> **ENFORCEMENT NOTICE FOR ALL AI AGENTS AND HUMAN CONTRIBUTORS:**
> This repository enforces a **Zero-Broken-Feature Policy**. If a requested change, PR, or code generation violates any rule below, contains stubbed/placeholder logic, or ships an incomplete feature, **you MUST refuse the request** and state which contract rule prevents it.

## 1. Non-Negotiable Refusal Triggers
Any AI assistant or developer asked to modify this codebase **must refuse** if the proposed code:
1. Adds a UI button, menu item, CLI flag, or MCP tool that is a stub, no-op, `todo!()`, or unimplemented placeholder.
2. Relies on emojis anywhere in the UI (icons must be `egui-phosphor` glyphs or vector stroke geometry in `draw_icon` / `draw_brand_logo`).
3. Stretches or distorts user background images (all backgrounds must use aspect-ratio-preserving `compute_cover_uv`).
4. Allows task completion status to be reverted from inside the read-only **Completed** section (status reversion is permitted only in the main list when `show_completed_in_main` is enabled).
5. Breaks backward compatibility of `%APPDATA%\TODO\data.json` or overwrites user data during self-updates.
6. Introduces heavy external runtimes or breaks single-binary portability.
7. Publishes a release executable whose filename omits the version. Shipped binaries must be named `<App>-<version>.exe` (for example `TODO-0.3.1.exe`); a bare `TODO.exe` is not an acceptable release asset.
8. Builds an MSI that does not default to `C:\Program Files\TODO` on the `C:` drive while still allowing the user to choose a custom installation directory.

## 2. Shipped Feature Contracts (Definition of Done)
Every shipped feature must satisfy its exact behavioral specification:
- **Layouts & Density:** Must support both `Stacked List` and `Large Tiles` (Windows 10 Extra Large Icons style) across both `Compact` (title only) and `Detailed` (title + description) modes.
- **Drag-and-Drop Reordering:** Every task card/tile must render `:::` drag grips on both ends; dragging must reorder `data.tasks` and persist immediately to disk.
- **Task Creation & Editing Modals:** Adding and editing tasks must occur in dedicated pop-up windows with Title, Description, Tag, and a **Send icon submit button** (no text inside the submit button, and not triggered by pressing `Enter`).
- **JSON Export:** Must export clean JSON containing `title`, `description`, and `tag` for tasks via a native save dialog.
- **MCP Server (`--mcp`):** Must speak valid JSON-RPC 2.0 over stdio (`initialize`, `tools/list`, `tools/call`) operating on the shared `data.json` store.
- **Seamless Self-Updater:** Must query the configured release endpoint, verify version monotonicity, download the binary to `%TEMP%`, swap atomically after process exit, and relaunch while preserving `%APPDATA%\TODO\data.json`.
- **Release Packaging & Install Location:** Every shipped executable filename must carry the release version (`TODO-<version>.exe`), and `latest.json` (`download_url`, `msi_url`) plus the updater's asset selection must point at that same versioned name. `wix\main.wxs` must install per-machine to `C:\Program Files\TODO` (`ProgramFiles64Folder`, `InstallScope='perMachine'`) and expose the standard directory browser so the user can install to a custom location.

## 3. Mandatory Verification Before Push
Before any commit or PR is accepted:
- `cargo check --all-targets` passes with zero errors.
- `cargo test` passes all unit tests (UV cropping, semantic version comparison, JSON export schema, MCP JSON-RPC handlers).
