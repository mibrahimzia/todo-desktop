# Phase 2 handoff (archived spec)

**Status: not applied.** This document records a handoff that was supplied for review. No file under `src/`, no `Cargo.toml`, and no build configuration was changed when this was committed. The reference implementations live in `docs/phase2-handoff/` and are not compiled.

Enable it only after the open questions at the bottom are answered.

## Scope decision

Dropping Pinokio, WebAssembly, and the Chrome Extension. Focus is exclusively the native Windows desktop app (`TODO.exe` / `TODO.msi` plus `--mcp`): fast, clean, rock-solid.

## Root causes identified

1. **Broken text wrapping in tile view.** In `LayoutMode::Grid`, the left grip, checkbox, text column, and right action buttons were all placed inside a single `horizontal_top` row, squeezing the title into a ~60 px strip (`Complet / e`). Moving the controls to a top row and letting title/description span the full tile width fixes it.
2. **Taskbar icon regression.** `0.3.0` replaced `assets/logo.png` with a blocky pixel-grid generator. Loading `include_bytes!("../assets/logo.png")` directly restores the crisp `0.2` taskbar icon.
3. **Broken drag and drop.** `Label::sense(Sense::click_and_drag())` inside a `ScrollArea` let the scroll container steal pointer drags. Explicit `allocate_exact_size(..., Sense::click_and_drag())` hitboxes fix pickup and reordering.
4. **Cluttered UI, settings titlebar, missing animations.** In dark mode, egui's noninteractive widget background was left unstyled, producing the harsh light-grey `Settings` titlebar; the sidebar also snapped open without width easing.
5. **Password-protected profile deletion.** Profiles support an optional password at creation time (and in the Profile Manager) that must be entered before the profile can be deleted.

## Original cleanup steps

The handoff asked for these steps in this order:

1. **Delete** root `pinokio.js`, `install.js`, `start.js`, `update.js`, and `docs/PINOKIO_GUIDE.md`.
2. **Replace** `src/models.rs`, `src/theme.rs`, `src/mcp.rs`, and `src/main.rs` with the reference versions. Keep `src/updater.rs` and `Cargo.toml` as-is.
3. **Verify** with `cargo test` and `cargo build --release`.

### What is already true in this repository

Step 1 is a no-op: none of those five files exist here. The root contains only `AGENTS.md`, `CONTRIBUTING.md`, `README.md`, `Cargo.toml` and friends, and `docs/` holds `MCP_GUIDE.md` and `USER_GUIDE.md`.

Step 2 is a genuine rewrite, not a patch. At the time of this archive `src/main.rs` is 2,174 lines and already contains grid handling (`is_grid`) and drag hitboxes, while `ProfileData::new` takes two arguments — the reference `models.rs` changes that signature to three. Applying it replaces substantially more code than the five symptoms above require.

Step 3 has dependencies already satisfied: `arboard`, `open`, `rfd`, and `image` are all present in `Cargo.toml`, so the reference `main.rs` would not need a dependency change.

## Reference implementations

| File | Covers |
| --- | --- |
| [`docs/phase2-handoff/models.rs.txt`](phase2-handoff/models.rs.txt) | `ProfileData::new(id, name, password)`, `password` field with `serde(default)`, exported caps and date-format helpers |
| [`docs/phase2-handoff/theme.rs.txt`](phase2-handoff/theme.rs.txt) | `EMBEDDED_LOGO_PNG` + `load_window_icon` from `assets/logo.png`; palette unchanged otherwise |
| [`docs/phase2-handoff/mcp.rs.txt`](phase2-handoff/mcp.rs.txt) | MCP server with `list_profiles`, `create_profile` (optional password), `switch_profile`, subtasks, attachments, color bands, export |
| [`docs/phase2-handoff/main.rs.txt`](phase2-handoff/main.rs.txt) | Grid layout rewrite, drag hitboxes, animated sidebar, dark-mode widget styling, password-guarded deletion |

These are stored as `.txt` so they are never compiled, formatted, or linted by accident.

## Open questions before enabling

- **Conflict with the shipping policy.** `AGENTS.md` now requires release executables to carry the version (`TODO-<version>.exe`) and the MSI to default to `C:\Program Files\TODO`. The reference `main.rs` still builds `target\release\TODO.exe` and nothing here changes `ci-release.yml` or `wix\main.wxs`, so applying it does not by itself satisfy that contract.
- **Password storage.** The reference implementation stores the deletion password as plaintext in `data.json` (`password: Option<String>`). That is a shared, user-readable file under `%APPDATA%`, so the password only deters casual deletion, not a determined user. Decide whether that is acceptable, or whether to hash it and migrate existing profiles.
- **Password scope.** The password gates deletion only. It does not gate switching to a profile, so a protected profile's tasks are still readable once selected. Confirm that matches the intent.
- **Regression surface.** The rewrite touches the self-updater entry point, the notification loop, background texture sync, and disk-file reconciliation. Those paths are unchanged in behaviour but re-authored, so they need a manual pass on a real install, not just `cargo test`.
- **`%APPDATA%\TODO\data.json` compatibility.** New fields are `#[serde(default)]`, so an older store should still load. Verify by loading a real 0.3.0 store before shipping a build that writes the new shape.

## Verification once applied

```powershell
cargo check --all-targets
cargo test
cargo build --release
```

`AGENTS.md` requires all three to pass before any push. None of them were run for this commit, because only documentation changed.
