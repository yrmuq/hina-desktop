# Hina Desktop · Linux design

This is a specification. The client and library have not shipped. The [server architecture](https://github.com/yrmuq/hina-server/blob/main/docs/architecture.md) owns the [planner rules](https://github.com/yrmuq/hina-server/blob/main/docs/planner.md), [sync protocol](https://github.com/yrmuq/hina-server/blob/main/docs/sync.md) and [shared examples](https://github.com/yrmuq/hina-server/blob/main/docs/examples.json).

## UI and process lifetime

The Rust GPUI client runs on native Wayland and X11. Follow [Planlet](https://github.com/skyarse/Planlet/tree/fecf9500d15b1498e30ea72f3cea72842fac39e2) for the list layout, interaction and window controls. Request client decorations and let the compositor decide which controls are available. When the system draws the frame, omit the custom caption buttons. Measure the workspace inside the frame. The sidebar overlays the list at 675 logical pixels or less. A pinned editor switches to an overlay at 960 or when the panes leave less than 300 pixels for tasks.

Keep Overdue above Today. Tomorrow starts Upcoming. The view menu filters by priority and label. Rescheduling respects these filters and project permissions. The date tooltip includes missed occurrences. Completed recurring occurrences stay in Completed. Support drag and keyboard reordering, undo and conflict feedback. Use a single draft for the inline editor, Quick Add and the optional side panel. Preserve invalid or conflicting edits. Show profile-specific features only when the corresponding Hina capability is available.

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
