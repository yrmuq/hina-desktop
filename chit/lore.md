## Required Behavior

- Use the original skyarse/Planlet desktop interface in list mode as the visual reference. Check changes against rendered native windows. Keep Hina data, account and server behavior independent of Planlet integrations.
- Request client decorations on Linux, only show supported caption buttons and avoid duplicating server decorations. Existing tasks open inline by default. Keep the same draft when changing editor presentation.
- Closing the last window exits the process so no tray or hidden worker persists.
- Key online profiles by `serverId|accountId` and verify cryptographic server identity (`POST /api/v1/identity/verify`) before sending tokens to a new server domain.
- Never pass user file, SMB, or NFS paths through a shell when launching `xdg-open` or reading clipboard images.
- Keep CalDAV import strictly one-time and read-only; never persist CalDAV server URLs, usernames, or passwords.
- Model subtasks as full-fledged tasks linked via `parent`; subtasks default to their parent's project, priority, color, date, and recurrence on creation, may be moved to their own project without losing their parent link, and are never auto-split by inbox/date routing. Same-project descendants cascade on move/trash/restore.
- Keep rotating credentials and server proof keys in Secret Service. Use an independent per-installation key (`profiles.key`) for local encrypted SQLite payloads so local-only use works without a keyring.
- Keep file uploads outside JSON batches. Authenticate staged bytes against both profile and image ID and persist upload mappings for safe retries.
- Keep rejected edits and migration sources. Private recovery uses an owned, unshared destination. Confirm online trash and project changes before reflecting them locally.
- Isolate Hina dev from stable data, credentials, activation sockets, autostart and desktop identity. Older builds used the stable path, which must remain untouched.
- Keep pending mutations and task changes in the same encrypted edit. Only clear saved edits after atomically replacing their base. Older binaries cannot replay this log.
- Purging one task follows only trashed descendants in its own project. Keep other branches recoverable and detach survivors from removed parents.
- Use only active projects for inbox and date bindings. When a project or its ancestor becomes unavailable, fall back only to a private default.
- Import only over HTTPS for CalDAV. Online calendar imports require server-enforced private destinations. Missing capabilities must never cause a fallback to an unguarded write.

## Compatibility Workarounds

- Keep Cantarell embedded in the binary. Bundle pinned `Roboto` (`Regular`/`Medium`/`Bold`) and `NotoColorEmoji.ttf` into the AppImage (`usr/share/hina/fonts`) and decode UI emojis directly from the bundled `NotoColorEmoji.ttf` CBDT/CBLC table via `harfrust` + `ttf-parser` into cached `RenderImage`s (`src/fonts.rs`) so host `fontconfig`, `Noto Sans Symbols`, `DejaVu Sans`, or COLRv1 emoji fonts can never override or break emojis on any Linux distribution.
