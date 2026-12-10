# TODO — User Guide

## Profiles & Multiple Windows
- On startup, choose an existing checklist profile or create a new one for a clean canvas.
- Click the **New Window** icon next to any profile to open multiple checklists side by side.
- **Password protection:** set a password when creating a profile and it will be required to delete it. Leave the field blank for an unprotected profile — deleting it then requires typing the profile name to confirm.

## Creating & Editing Tasks
- Click **+ New** in the top bar to open the task pop-up.
- **Character Limits:** Title (`120` chars), Description (`1,000` chars), Subtask Title (`100` chars), Subtask Description (`300` chars), URLs (`2,048` chars each).
- **Inline Tags:** Create new tags directly inside the **Tag** dropdown menu.
- **Attachments:** Click **Attach File...** or press **`Ctrl + V`** anywhere in the task modal to paste a screenshot/image directly.
- **Subtasks:** Add up to **25** subtasks per task. Completing all subtasks automatically completes the parent task; unchecking any subtask reverts the parent to `TO BE DONE`.
- **Submit:** Click the **Send icon** button (Enter does not prematurely submit).

## Reordering & Layouts
- Drag a task by the `:::` grips on either end of its card or tile (left grip on stacked lists, right grip on tiles); the new order is saved immediately.
- Switch between **Stacked List** and **Large Tiles** with the layout icon in the top bar, and **Compact** / **Detailed** density with the density icon next to it.

## Deadlines, Color Bands & Completed Lock
- Default date format is `DD-MMM-YYYY` (e.g., `09-Dec-2026 18:00`) and can be customized in **Settings**.
- The deadline picker has **Hour** and **Minute** steppers next to the date field, so you never have to hand-type the time.
- Once a task is marked **DONE**, open **Edit** to adjust its **Completed Date** if needed.
- Click the **Padlock icon** on the **Completed** header to unlock/lock status reversion.

## Notifications
- Enable **Deadline alerts** in **Settings** to get native Windows toasts (shown as **TODO**, with the app icon in the Action Center) plus an in-app banner when a deadline arrives or is about to.
- Set how many minutes ahead to be warned with **Lead (min)**, from `1` to `1440`.

## MCP server (AI agents)
- **Settings → MCP Server (Local)** has a single toggle that starts and stops the server while the app is open; the URL (`http://127.0.0.1:8765/mcp` by default) is shown with a **Copy** button.
- It only listens on `127.0.0.1` and is off by default. The port can be changed while it is stopped.
- `TODO.exe --mcp` (stdio) still works for clients that launch the app themselves.
- See `docs/MCP_GUIDE.md` for client setup.

