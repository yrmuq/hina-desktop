# Hina Desktop · Linux design

This is a specification. The client and library have not shipped. The [server architecture](https://github.com/yrmuq/hina-server/blob/main/docs/architecture.md) owns the [planner rules](https://github.com/yrmuq/hina-server/blob/main/docs/planner.md), [sync protocol](https://github.com/yrmuq/hina-server/blob/main/docs/sync.md) and [shared examples](https://github.com/yrmuq/hina-server/blob/main/docs/examples.json).

## UI and process lifetime

Build a Rust GPUI application for native Wayland and native X11. Use Planify as a reference for hierarchy and direct editing. A sidebar holds search, Inbox, Today, Tomorrow, Next, Recurring, Completed, the expandable project tree, tags, trash and settings. The virtualized list groups tasks by day or project. The right-hand editor overlays the list, preserving its width. Settings open in a centered dialog. Preserve scroll position and keyboard focus when a sync delta moves a row. Do not expose hidden bindings as duplicate projects.

Keep Overdue above today. Tomorrow is also the first day of Next. Show one missed-count badge per recurring task. In shared lists show member initials alongside colored completion strikes. Completed occurrences go to Completed. Support reorder by dragging and keyboard, explicit undo and a visible pending or conflict state. Do not add a calendar grid, tray or language parsing to capture.

Close the last window to terminate the process. Finish local commits, leave pending network work in durable queues and release the instance lock. Never block exit waiting for the server. No resident tray or hidden worker. Live delivery stops on exit. Reconcile missed events on next launch. Offer opt-in login startup, system notifications while running and quick capture through supported global shortcut facilities. Document unavailable compositor features and keep a normal launch shortcut as fallback.

## Headless client crate

This repository owns an independently buildable Rust library consumed by GPUI and [Android](https://github.com/yrmuq/hina-mobile). Keep GPUI, portals, JNI and window state out of its dependency graph. Publish compatible bindings from a single pinned source revision after measuring the bridge. No branch tracking for native artifacts.

| Interface | Contract |
|---|---|
| Open profile | Resolve local or server-backed mode, acquire exclusive migration lock, open encrypted SQLite with an OS-protected key |
| Observe list | Subscribe by view and cursor, emit bounded snapshots then coalesced deltas keyed by task ID, cancel on disposal |
| Submit command | Validate and commit row and outbox atomically. Return local result without waiting for HTTP |
| Sync state | Expose offline, syncing, blocked access, conflict and retry status. Preserve drafts on recoverable errors |
| Stage attachment | Accept an authorized stream and metadata, durably stage bytes before acknowledging. Never read arbitrary paths for remote tools |
| Import ICS | Preview losses and duplicates, confirm, commit atomically and return counts |
| Close profile | Cancel subscriptions, flush local work and release handles. Reject callbacks on disposed views |

Use a serialized writer and bounded readers off the UI thread. Index list filters and fetch children on demand. Decode thumbnails asynchronously with memory limits. Avoid rebuilding whole trees or crossing the Kotlin bridge per row. Choose SQLite encryption and keyring integration only after testing packaging on both display stacks. Fail safely when the keyring is unavailable.

## Platform integration

- Resolve file, NFS and SMB references through user-configured prefix mappings and OS handlers. Use portals in sandboxed builds. Never pass user paths to a shell. Support clipboard images, file picker and drag-and-drop.
- Keep the server address editable. Verify identity continuity before sending tokens to a new address. Never include a share password or access token in a stored link.
- Ship UTF-8 languages/English.ini and languages/Russian.ini with stable numeric keys and English fallback. Auto checks LANGUAGE, LC_ALL, LC_MESSAGES and LANG. Switch language and light, dark or system theme live. Share the versioned Unicode Emoji catalog with Android, including ZWJ sequences, skin tones and flags. Track the dataset via Renovate and check glyph coverage before merging.
- Keep window geometry and startup preferences local. Sync sorting, task visibility and project bindings. Administration lives only in the separate web UI.

## Release evidence

Exercise native Wayland without XWayland and X11 without a compositor, AppImage and Flatpak. Verify keyboard focus, mixed scaling across displays, long Russian labels, high contrast, inaccessible mounts and offline restart. Run shared examples plus shutdown during upload and after database commit. Confirm no process remains after closing. Measure the [performance gates](https://github.com/yrmuq/hina-server/blob/main/docs/delivery.md) before choosing the final bridge.
